use std::fmt;
use std::fs::{self, File};
use std::os::fd::OwnedFd;
use std::os::unix::fs::MetadataExt as _;
use std::path::Path;

use smithay::backend::allocator::dmabuf::{Dmabuf, DmabufFlags};
use smithay::backend::allocator::gbm::GbmDevice;
use smithay::backend::allocator::{Fourcc as SmithayFourcc, Modifier as SmithayModifier};
use smithay::backend::egl::{EGLContext, EGLDisplay};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::renderer::{Bind as _, ExportMem as _};
use smithay::utils::Rectangle;

use crate::event::DmabufDescription;
use crate::guard;
use crate::hyprland_config::Rgb;
use crate::offer::DeviceId;

#[derive(Debug)]
pub struct ReadbackError(String);

impl fmt::Display for ReadbackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ReadbackError {}

fn fail(step: &str) -> impl Fn(&dyn fmt::Debug) -> ReadbackError + '_ {
    move |detail: &dyn fmt::Debug| ReadbackError(format!("{step}: {detail:?}"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<Rgb> {
        let index: usize = usize::try_from((u64::from(y) * u64::from(self.width) + u64::from(x)) * 4).ok()?;
        let pixel: &[u8] = self.rgba.get(index..index + 3)?;
        Some(Rgb::new(pixel[0], pixel[1], pixel[2]))
    }

    #[must_use]
    pub fn centre(&self) -> Option<Rgb> {
        self.pixel(self.width / 2, self.height / 2)
    }
}

pub struct Readback {
    renderer: GlesRenderer,
}

pub fn device_of(render_node: &Path) -> Result<DeviceId, ReadbackError> {
    fs::metadata(render_node)
        .map(|metadata: fs::Metadata| DeviceId(metadata.rdev()))
        .map_err(|error: std::io::Error| fail("stat render node")(&error))
}

impl Readback {
    pub fn new(render_node: &Path) -> Result<Readback, ReadbackError> {
        guard::ensure_only_device(device_of(render_node)?).map_err(|error| ReadbackError(error.to_string()))?;
        let node: File = File::options()
            .read(true)
            .write(true)
            .open(render_node)
            .map_err(|error: std::io::Error| fail("open render node")(&error))?;
        let gbm: GbmDevice<File> = GbmDevice::new(node).map_err(|error: std::io::Error| fail("gbm")(&error))?;
        let display: EGLDisplay = unsafe { EGLDisplay::new(gbm) }.map_err(|error| fail("egl display")(&error))?;
        let context: EGLContext = EGLContext::new(&display).map_err(|error| fail("egl context")(&error))?;
        let renderer: GlesRenderer = unsafe { GlesRenderer::new(context) }.map_err(|error| fail("gles")(&error))?;
        Ok(Readback { renderer })
    }

    pub fn read(&mut self, description: &DmabufDescription) -> Result<Image, ReadbackError> {
        let width: i32 = i32::try_from(description.width).map_err(|error| fail("width")(&error))?;
        let height: i32 = i32::try_from(description.height).map_err(|error| fail("height")(&error))?;
        let fourcc: SmithayFourcc =
            SmithayFourcc::try_from(description.format.fourcc.0).map_err(|error| fail("fourcc")(&error))?;
        let flags: DmabufFlags = if description.y_inverted {
            DmabufFlags::Y_INVERT
        } else {
            DmabufFlags::empty()
        };
        let mut builder = Dmabuf::builder(
            (width, height),
            fourcc,
            SmithayModifier::from(description.format.modifier.0),
            flags,
        );
        for (index, plane) in description.planes.iter().enumerate() {
            let fd: OwnedFd = plane.fd.try_clone().map_err(|error| fail("dup plane fd")(&error))?;
            let index: u32 = u32::try_from(index).map_err(|error| fail("plane index")(&error))?;
            builder.add_plane(fd, index, plane.offset, plane.stride);
        }
        let mut dmabuf: Dmabuf = builder
            .build()
            .ok_or_else(|| ReadbackError("invalid dma-buf description".into()))?;
        let target = self
            .renderer
            .bind(&mut dmabuf)
            .map_err(|error| fail("bind dma-buf")(&error))?;
        let mapping = self
            .renderer
            .copy_framebuffer(
                &target,
                Rectangle::from_size((width, height).into()),
                SmithayFourcc::Abgr8888,
            )
            .map_err(|error| fail("copy framebuffer")(&error))?;
        drop(target);
        let rgba: Vec<u8> = self
            .renderer
            .map_texture(&mapping)
            .map_err(|error| fail("map texture")(&error))?
            .to_vec();
        Ok(Image {
            width: description.width,
            height: description.height,
            rgba,
        })
    }
}
