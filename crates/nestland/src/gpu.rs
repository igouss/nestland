use std::fs;
use std::os::fd::{AsRawFd as _, FromRawFd as _, IntoRawFd as _, OwnedFd, RawFd};
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

use ash::vk;
use gpui_wgpu::wgpu;
use gpui_wgpu::wgpu::hal::api::Vulkan;
use nestland_host::event::DmabufDescription;
use nestland_host::offer::Fourcc;

const FORMAT: vk::Format = vk::Format::B8G8R8A8_UNORM;
const USAGE: vk::ImageUsageFlags = vk::ImageUsageFlags::SAMPLED;
const CREATED_LAYOUT: vk::ImageLayout = vk::ImageLayout::UNDEFINED;
const FOREIGN_LAYOUT: vk::ImageLayout = vk::ImageLayout::GENERAL;

pub fn check_adapter(info: &wgpu::AdapterInfo, render_node: &Path) -> Result<(), String> {
    if info.backend != wgpu::Backend::Vulkan {
        return Err(format!(
            "GPUI picked the {:?} backend; nestland needs Vulkan",
            info.backend
        ));
    }
    if info.device_type == wgpu::DeviceType::Cpu {
        return Err(format!("GPUI picked the software adapter {:?}", info.name));
    }
    let metadata: fs::Metadata =
        fs::metadata(render_node).map_err(|error| format!("{}: {error}", render_node.display()))?;
    let device: PathBuf = fs::canonicalize(format!(
        "/sys/dev/char/{}:{}/device",
        libc::major(metadata.rdev()),
        libc::minor(metadata.rdev())
    ))
    .map_err(|error| format!("cannot find the device of {}: {error}", render_node.display()))?;
    let bus_id: String = device
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    if !info.device_pci_bus_id.is_empty() {
        return if info.device_pci_bus_id == bus_id {
            Ok(())
        } else {
            Err(format!(
                "GPUI picked the adapter at {} but the render node {} is at {bus_id}",
                info.device_pci_bus_id,
                render_node.display()
            ))
        };
    }
    let read_id = |name: &str| -> Option<u32> {
        let text: String = fs::read_to_string(device.join(name)).ok()?;
        u32::from_str_radix(text.trim().trim_start_matches("0x"), 16).ok()
    };
    if read_id("vendor") == Some(info.vendor) && read_id("device") == Some(info.device) {
        Ok(())
    } else {
        Err(format!(
            "GPUI picked {:?} ({:04x}:{:04x}), which is not the render node {}",
            info.name,
            info.vendor,
            info.device,
            render_node.display()
        ))
    }
}

fn has_extension(hal: &wgpu::hal::vulkan::Device, name: &std::ffi::CStr) -> bool {
    hal.enabled_device_extensions().contains(&name)
}

pub fn importable_modifiers(device: &wgpu::Device) -> Result<Vec<u64>, String> {
    let hal = unsafe { device.as_hal::<Vulkan>() }.ok_or("GPUI's device is not a Vulkan device")?;
    for required in [
        ash::khr::external_memory_fd::NAME,
        ash::ext::external_memory_dma_buf::NAME,
        ash::ext::image_drm_format_modifier::NAME,
    ] {
        if !has_extension(&hal, required) {
            return Err(format!("GPUI's Vulkan device was created without {required:?}"));
        }
    }
    let instance: &ash::Instance = hal.shared_instance().raw_instance();
    let physical: vk::PhysicalDevice = hal.raw_physical_device();
    let mut list: vk::DrmFormatModifierPropertiesListEXT = vk::DrmFormatModifierPropertiesListEXT::default();
    let mut properties: vk::FormatProperties2 = vk::FormatProperties2::default().push_next(&mut list);
    unsafe { instance.get_physical_device_format_properties2(physical, FORMAT, &mut properties) };
    let count: usize = usize::try_from(list.drm_format_modifier_count).map_err(|error| error.to_string())?;
    let mut entries: Vec<vk::DrmFormatModifierPropertiesEXT> =
        vec![vk::DrmFormatModifierPropertiesEXT::default(); count];
    let mut list: vk::DrmFormatModifierPropertiesListEXT =
        vk::DrmFormatModifierPropertiesListEXT::default().drm_format_modifier_properties(&mut entries);
    let mut properties: vk::FormatProperties2 = vk::FormatProperties2::default().push_next(&mut list);
    unsafe { instance.get_physical_device_format_properties2(physical, FORMAT, &mut properties) };
    Ok(entries
        .iter()
        .filter(|entry: &&vk::DrmFormatModifierPropertiesEXT| {
            entry
                .drm_format_modifier_tiling_features
                .contains(vk::FormatFeatureFlags::SAMPLED_IMAGE)
                && supports_import(instance, physical, entry.drm_format_modifier)
        })
        .map(|entry: &vk::DrmFormatModifierPropertiesEXT| entry.drm_format_modifier)
        .collect())
}

fn supports_import(instance: &ash::Instance, physical: vk::PhysicalDevice, modifier: u64) -> bool {
    let mut modifier_info: vk::PhysicalDeviceImageDrmFormatModifierInfoEXT =
        vk::PhysicalDeviceImageDrmFormatModifierInfoEXT::default()
            .drm_format_modifier(modifier)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
    let mut external_info: vk::PhysicalDeviceExternalImageFormatInfo =
        vk::PhysicalDeviceExternalImageFormatInfo::default()
            .handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
    let info: vk::PhysicalDeviceImageFormatInfo2 = vk::PhysicalDeviceImageFormatInfo2::default()
        .format(FORMAT)
        .ty(vk::ImageType::TYPE_2D)
        .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
        .usage(USAGE)
        .push_next(&mut modifier_info)
        .push_next(&mut external_info);
    let mut external_properties: vk::ExternalImageFormatProperties = vk::ExternalImageFormatProperties::default();
    let mut properties: vk::ImageFormatProperties2 =
        vk::ImageFormatProperties2::default().push_next(&mut external_properties);
    let supported: bool =
        unsafe { instance.get_physical_device_image_format_properties2(physical, &info, &mut properties) }.is_ok();
    supported
        && external_properties
            .external_memory_properties
            .external_memory_features
            .contains(vk::ExternalMemoryFeatureFlags::IMPORTABLE)
}

fn same_buffer(planes: &[nestland_host::event::DmabufPlane]) -> Result<(), String> {
    let identity = |fd: &OwnedFd| -> Result<(u64, u64), String> {
        let file: fs::File = fs::File::from(fd.try_clone().map_err(|error| error.to_string())?);
        let metadata: fs::Metadata = file.metadata().map_err(|error| error.to_string())?;
        Ok((metadata.dev(), metadata.ino()))
    };
    let first: (u64, u64) = identity(&planes.first().ok_or("a dma-buf without planes")?.fd)?;
    for plane in planes {
        if identity(&plane.fd)? != first {
            return Err("the dma-buf's planes live in different buffers, which nestland does not import".into());
        }
    }
    Ok(())
}

pub fn import(device: &wgpu::Device, dmabuf: &DmabufDescription) -> Result<wgpu::Texture, String> {
    if dmabuf.format.fourcc != Fourcc::XRGB8888 && dmabuf.format.fourcc != Fourcc::ARGB8888 {
        return Err(format!("fourcc {:#010x} is not XR24 or AR24", dmabuf.format.fourcc.0));
    }
    same_buffer(&dmabuf.planes)?;
    let extent: wgpu::Extent3d = wgpu::Extent3d {
        width: dmabuf.width,
        height: dmabuf.height,
        depth_or_array_layers: 1,
    };
    let hal_texture: wgpu::hal::vulkan::Texture = {
        let hal = unsafe { device.as_hal::<Vulkan>() }.ok_or("GPUI's device is not a Vulkan device")?;
        let raw: &ash::Device = hal.raw_device();
        let instance: &ash::Instance = hal.shared_instance().raw_instance();
        let layouts: Vec<vk::SubresourceLayout> = dmabuf
            .planes
            .iter()
            .map(|plane| vk::SubresourceLayout {
                offset: u64::from(plane.offset),
                size: 0,
                row_pitch: u64::from(plane.stride),
                array_pitch: 0,
                depth_pitch: 0,
            })
            .collect();
        let mut external: vk::ExternalMemoryImageCreateInfo =
            vk::ExternalMemoryImageCreateInfo::default().handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
        let mut explicit: vk::ImageDrmFormatModifierExplicitCreateInfoEXT =
            vk::ImageDrmFormatModifierExplicitCreateInfoEXT::default()
                .drm_format_modifier(dmabuf.format.modifier.0)
                .plane_layouts(&layouts);
        let info: vk::ImageCreateInfo = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(FORMAT)
            .extent(vk::Extent3D {
                width: dmabuf.width,
                height: dmabuf.height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
            .usage(USAGE)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(CREATED_LAYOUT)
            .push_next(&mut external)
            .push_next(&mut explicit);
        let image: vk::Image =
            unsafe { raw.create_image(&info, None) }.map_err(|error| format!("vkCreateImage: {error}"))?;
        let memory: vk::DeviceMemory = match bind(instance, raw, hal.raw_physical_device(), image, &dmabuf.planes[0].fd)
        {
            Ok(memory) => memory,
            Err(error) => {
                unsafe { raw.destroy_image(image, None) };
                return Err(error);
            }
        };
        let descriptor: wgpu::hal::TextureDescriptor<'_> = wgpu::hal::TextureDescriptor {
            label: Some("nest frame"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUses::RESOURCE,
            memory_flags: wgpu::hal::MemoryFlags::empty(),
            view_formats: Vec::new(),
        };
        unsafe {
            hal.texture_from_raw_foreign(
                image,
                &descriptor,
                None,
                wgpu::hal::vulkan::TextureMemory::Dedicated(memory),
                FOREIGN_LAYOUT,
            )
        }
    };
    let descriptor: wgpu::TextureDescriptor<'_> = wgpu::TextureDescriptor {
        label: Some("nest frame"),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Bgra8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    };
    Ok(unsafe { device.create_texture_from_hal::<Vulkan>(hal_texture, &descriptor) })
}

fn bind(
    instance: &ash::Instance,
    raw: &ash::Device,
    physical: vk::PhysicalDevice,
    image: vk::Image,
    fd: &OwnedFd,
) -> Result<vk::DeviceMemory, String> {
    let fd_api: ash::khr::external_memory_fd::Device = ash::khr::external_memory_fd::Device::new(instance, raw);
    let mut fd_properties: vk::MemoryFdPropertiesKHR = vk::MemoryFdPropertiesKHR::default();
    unsafe {
        fd_api.get_memory_fd_properties(
            vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT,
            fd.as_raw_fd(),
            &mut fd_properties,
        )
    }
    .map_err(|error| format!("vkGetMemoryFdPropertiesKHR: {error}"))?;
    let requirements: vk::MemoryRequirements = unsafe { raw.get_image_memory_requirements(image) };
    let bits: u32 = requirements.memory_type_bits & fd_properties.memory_type_bits;
    let memory_properties: vk::PhysicalDeviceMemoryProperties =
        unsafe { instance.get_physical_device_memory_properties(physical) };
    let type_index: u32 = (0..memory_properties.memory_type_count)
        .find(|index: &u32| bits & (1 << index) != 0)
        .ok_or_else(|| {
            format!(
                "no memory type fits both the image ({:#b}) and the dma-buf",
                requirements.memory_type_bits
            )
        })?;
    let owned: OwnedFd = fd.try_clone().map_err(|error| format!("dup dma-buf fd: {error}"))?;
    let raw_fd: RawFd = owned.into_raw_fd();
    let mut import: vk::ImportMemoryFdInfoKHR = vk::ImportMemoryFdInfoKHR::default()
        .handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT)
        .fd(raw_fd);
    let mut dedicated: vk::MemoryDedicatedAllocateInfo = vk::MemoryDedicatedAllocateInfo::default().image(image);
    let allocate: vk::MemoryAllocateInfo = vk::MemoryAllocateInfo::default()
        .allocation_size(requirements.size)
        .memory_type_index(type_index)
        .push_next(&mut import)
        .push_next(&mut dedicated);
    let memory: vk::DeviceMemory = match unsafe { raw.allocate_memory(&allocate, None) } {
        Ok(memory) => memory,
        Err(error) => {
            drop(unsafe { OwnedFd::from_raw_fd(raw_fd) });
            return Err(format!("vkAllocateMemory (import dma-buf): {error}"));
        }
    };
    if let Err(error) = unsafe { raw.bind_image_memory(image, memory, 0) } {
        unsafe { raw.free_memory(memory, None) };
        return Err(format!("vkBindImageMemory: {error}"));
    }
    Ok(memory)
}
