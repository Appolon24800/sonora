# API 36 emulator: the Vulkan driver crashes when a debug build names an object

Ubuntu VM, 2026-12-02 07:31 CET. AVD `sonora_api36` (Google APIs x86_64, API 36, revision 7,
emulator 37.2.12, `-gpu auto`, software rendering through lavapipe). Sonora `5eb0bcc9` plus the
lifecycle and keyboard changes, gpui-mobile `7960682`, x86_64 debug APK, SHA-256
`527c929c64f0b306e48b7d147cc81a68e6bf7cdeec79a805a7c7954d173b306b`.

## What happened

The T3 device command installed the APK and ran `open app.sonora`. Android displayed the Activity
after 1.047 s. 3.4 s after the process started, GPUI's render thread took `SIGSEGV` while it created
the wgpu device, and the process died. The screen stayed on the launcher.
[Tombstone excerpt](2026-12-02-api36-vulkan-crash/tombstone.txt)

```
F libc: Fatal signal 11 (SIGSEGV), code 128 (SI_KERNEL), fault addr 0x0 in tid 5542 (Thread-3), pid 5512 (app.sonora)
#00 pc 00000000000f551b  /vendor/lib64/hw/vulkan.ranchu.so (vk_common_SetDebugUtilsObjectNameEXT+283)
#01 pc 00000000047a5ddd  base.apk!libsonora.so
```

`llvm-symbolizer` on the built `libsonora.so` resolved the Sonora frames:

```
wgpu_hal::vulkan::Device::create_bind_group_layout
wgpu_core::indirect_validation::dispatch::Dispatch::new
wgpu_core::indirect_validation::IndirectValidation::new
wgpu_core::device::resource::Device::new
wgpu_core::instance::Adapter::create_device_and_queue_from_hal
wgpu::Adapter::request_device
gpui_wgpu::WgpuContext::select_adapter_and_device
gpui_wgpu::WgpuRenderer::new::<gpui_mobile::android::window::RawAndroidWindow>
gpui_mobile::android::window::AndroidWindow::new
gpui_mobile::android::platform::AndroidPlatform::open_window
gpui_mobile::android::host::render_thread (host.rs:199)
```

## Why

`gpui_wgpu` creates its `wgpu::Instance` with `InstanceFlags::default()`, which is
`DEBUG | VALIDATION | VALIDATION_INDIRECT_CALL` whenever `wgpu-types` was built with debug
assertions. `DEBUG` enables `VK_EXT_debug_utils`, and `wgpu-hal` then calls
`vkSetDebugUtilsObjectNameEXT` for every object it creates. A debug build always takes this path.

The API 36 image's guest driver (`vulkan.ranchu.so`, gfxstream "kumquat" protocol, BuildId
`2382e7136b40a899db31be33fce20645`) dereferences a field of the handle's box that is not a pointer
for a descriptor set layout: at `+0x11b` it loads `*(r13 + 0x40)` with `r13 = 0x2f6f000000010101`,
a non-canonical address, which the CPU reports as `SI_KERNEL`. The API 35 image's driver does not
crash on the same call: the API 35 run at 01:09 kept its process resumed.

A release build does not call the function. Nothing in Sonora can turn the flag off for a debug
build without a change in `gpui_wgpu` (`InstanceFlags::from_env_or_default()` would allow
`WGPU_DEBUG=0`) or in Cargo: passing `--config profile.dev.package.wgpu-types.debug-assertions=false`
changes the profile hash of every crate and rebuilt the 509 crates of the dependency graph.

## Consequence

Use `sonora_core` (API 35) for every device check of a debug build, as the brief says. The API 36
AVD stays useful for lifecycle, permission and system-UI checks only once a release-mode GPUI build
exists, or once `gpui_wgpu` reads its instance flags from the environment.
