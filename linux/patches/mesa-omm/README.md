# Experimental RADV opacity micromap port

This source patch ports the work in [Mesa MR !41658](https://gitlab.freedesktop.org/mesa/mesa/-/merge_requests/41658) to the Mesa source snapshot at `d5dd8dc0`. It is an experimental, opt-in driver experiment for reviewers, not a LARP rendering feature or a system driver update. LARP does not build, install, select, or enable this driver.

## Provenance

The underlying Mesa work is by **Konstantin Seurer**. The port and conflict resolution were committed locally as `adddeba5c44332a7cc9c77dd4e95ca6d07e040a2`, with Mesa snapshot commit `c61d1a13c4c1c16d07aebdef894d8d74949557e7` as its first parent. The original MR series retained in that local history comprises:

- `f3fdaee13b4838b9f32f167d75fd37296261965d` — spirv: Implement opacity micromap
- `7cb79f28dc48844ecb924afa150f5a8d5697ce12` — vulkan: Add micromap related defines
- `7ce8b307047a1f9a2d77b0a0f33b0cf9256f4e68` — vulkan: Store micromap information inside the BVH
- `0248ae756e59fba8f84b364ae0c682db869f55de` — radv: Implement VK_KHR_opacity_micromap

The patch carries the affected files' existing copyright notices and licenses. It is a first-parent diff, and does not contain the separate uncommitted audit or experimental fast-math changes. The [MR discussion](https://gitlab.freedesktop.org/mesa/mesa/-/merge_requests/41658#note_3845129) describes the port.

## Checking the patch

On a clean Mesa checkout at the matching `d5dd8dc0` snapshot, check the patch before applying it:

```sh
git -C /path/to/mesa apply --check /absolute/path/to/mesa-27-omm.patch
```

`mesa-27-omm.patch` SHA-256: `8b19b65cd42491a57cd10da3bb6e7c55e984aaa8ea34c506b3da0373869bdfcc`.

## Reported validation and limits

On a Radeon 8060S (PCI `1002:1586`) under CachyOS, the experimental RADV build reported `VK_KHR_opacity_micromap` and `micromap=true`. Two Vulkan CTS ray-tracing pipeline cases passed. On GE-Proton11-17 with vkd3d-proton `16ff748`, a D3D12 `DispatchRays` test reported 45,964 checks and zero failures; its inline `RayQuery` companion was skipped because Shader Model 6.9 was not reported. Details and case names are recorded in [Neo issue #80](https://github.com/larpcity/larpcity-neo/issues/80).

Those tests used LarpCity Neo's runtime environment, not this `linux-test` branch. In an instrumented Neo gameplay sample, 56,845 triangle geometry descriptors were observed and none had OMM attached. Capability and synthetic tests therefore do not establish that LARP gameplay uses OMM, that it improves performance, or that this patch has been validated on other devices or drivers.
