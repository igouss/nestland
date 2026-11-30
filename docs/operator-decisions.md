# Operator decisions

The owner's words, verbatim, with the date and what each approves. Agents
read their authority here and nowhere else; anything not listed goes back to
the owner.

## 2026-11-30

> greenfield project, we can choose whatever works better

Approves: gpui-ce 0.3.0 as the GPUI flavour.

> we will patch any workaround, tell the agent to keep wgpu-hal patch. vendor
> gpui-ce and patch it, we'll do it properly from the beginning, re first frame
> corruption - we can workaround it if it corrupts just the first frame, and
> compression offers performance.

Approves: vendoring wgpu-hal and gpui-ce in this repository and patching them;
fixing causes in the vendored code instead of app-side workarounds; keeping
the compressed (CCS) modifier on offer if its corruption is fixed or confined
to start-up. Nothing else.

> I did not say this project is licensed, this is a personal project, with no
> license constraints.

> I love GPL too

The second answered the question "write our own, or borrow GPL code and
publish as GPL-3.0". Approves: licensing the project GPL-3.0-or-later and
adapting GPL-3.0-or-later code (with its copyright notice kept and the source
listed in NOTICE). Nothing else.
