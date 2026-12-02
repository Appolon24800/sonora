# Safe-area layout on Android

The shared root pads its children by the union of the system bars, cutout and keyboard insets.
The workspace, player bar, sidebars and fullscreen player now size their content from the same
area. Quick search and the cover viewer position their controls within it while their backdrops
cover the window. GPUI refreshes the window when the insets change, so the shared views recalculate their
layout even if the native surface stays the same size.

## Device check

On the Ubuntu VM, the T3 Device panel found the local x86_64 `sonora_api36` AVD. Both boot
requests returned `The emulator process for "sonora_api36" exited with code 1 before coming
online.` The SDK's `emulator -accel-check` reported `This user doesn't have permissions to use
KVM (/dev/kvm).` A direct read-write open of `/dev/kvm` returned `PermissionError: [Errno 13]
Permission denied`. The device hub's process groups did not include `kvm` (991).

The existing two-ABI debug APK had SHA-256
`fcef2cad4c484df97bc99b67ed67b83743e231ac8e775cd1424f1f6e35a28ff7`.
`apksigner verify --verbose` validated its v2 signature and
`zipalign -c -P 16 4` passed. `file` identified `libsonora.so` as a stripped Android ELF for
ARM64 and x86_64 in their respective APK entries. This package predates the layout change.

Once the Device panel can boot, rotate the shared workspace and fullscreen player on a phone
with a cutout. At a window width near the `Room::Wide` threshold of 740 logical pixels, check
that a side inset which takes the usable width below that threshold selects the narrow fullscreen layout
and keeps queue and lyrics reachable. Open a search field and check that its controls stay above
the keyboard while the viewport changes. In the cover viewer, check that the artwork stays under
the zoom anchor and the controls stay inside the cutout and navigation bar. Save captures from
both orientations.
