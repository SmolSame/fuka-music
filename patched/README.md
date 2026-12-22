# Patched GPUI renderer

A copy of `gpui_renderer_wgpu` from [sonorahq/gpui](https://github.com/sonorahq/gpui) at `469cee3`,
under the Apache License 2.0. `[patch]` in the root `Cargo.toml` puts it in place of the original.
The other GPUI crates come from Sonora's repository as before.

What Fuka changed:

- `src/wgpu_context.rs`, `src/wgpu_renderer.rs`: Vulkan is asked for a card before OpenGL, whose
  driver is not loaded unless Vulkan has none.
- `src/system_fonts.rs`: a font that stands in for missing characters is loaded in two weights
  instead of all of them.
- `src/shaders.wgsl`, `src/shaders_backdrop_mix.wgsl`: the edge of a backdrop can bend what lies
  behind it, as liquid glass does. `ui::glass` says how it is asked.
- `Cargo.toml`: versions written out, since the crate left its workspace, and no benchmarks.

When Sonora moves to a newer GPUI, copy the crate again and carry these changes over.
