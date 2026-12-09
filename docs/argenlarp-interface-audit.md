# ARGENLARP runtime center: source audit and implementation plan

Audited base: `73bf4ab2060b9b1b0f05a7a65ff1d315be9ab6a0`, the default
`integration/optimization` branch of `bashhie/Argenlarp`. The supplied source
archive is not a Git checkout; the two supplied agent checkouts point at a
missing Git common directory. Work therefore uses a separate clone. No existing
working tree, installed game, save, or cache is an output destination.

## Architecture and ownership

```mermaid
flowchart LR
  CLI[apps/larp: startup, image loader, hooks] --> HLE[larp-hle: runtime and input]
  CLI --> Table[larp-game: verified build tables and setting definitions]
  HLE --> Settings[settings: State mutex, wanted/running/queued]
  Table --> Settings
  Input[GameInput: keyboard, XInput, HID, SDL] --> Settings
  Settings --> Hooks[title settings update and frame reset hooks]
  Settings --> GPU[larp-gpu: typed runtime setters]
  Settings --> View[owned view snapshot]
  View --> Overlay[existing GDI painter and D3D12 overlay compositor]
  GPU --> Overlay
  GPU --> Workers[shader translation and PSO workers]
  HLE --> Storage[DirectStorage scheduler and decode workers]
  Config[larp-core Config and logging] --> HLE
```

The workspace contains `larp-core`, `larp-pe`, `larp-loader`, `larp-hle`,
`larp-gpu`, `larp-shader`, `larp-formats`, `larp-pipeline`, `larp-game`,
`larp-tracy`, and the `larp` CLI. There is no general entity/world API crate.
The layer runs a console title; it is not a conventional game engine with a
script-native registry exposed to Rust.

`larp-hle/src/settings.rs` owns settings under one mutex. `Opt` retains stable
definitions, persisted request, running request, pending title change, title
default, and environment override. Title fields are only written at the
existing settings-manager hooks. Resource-reset settings go through the title's
own frame reset. `larp-gpu/src/host.rs` owns the D3D12 device and queues; it is
process-lived. Inspection must use `host_if_initialized`, never `host`, since
the latter can create the device. UI must not retain resources or enter the
submission mutex. Window mode changes are posted to the window thread.

`overlay.rs` has a single middle slot, a corner HUD slot and a progress slot.
`settings/look.rs` paints an owned view through GDI; the existing overlay uploads
and composites it after presentation. The classic text panel is the fallback.
There is no egui/ImGui/browser renderer. The painter scales a 1920x1080 logical
layout into the output; keyboard and controller are supported, pointer hit
testing is absent. Mouse capture hands off on F10 and returns on close. Input
swallowing is limited to closing inputs and bounded to two seconds.

Persistence: `Config.data_dir/<title-id>/settings.ini`, `menu_style.ini` beside
it, and existing `controls.ini` selection. `Config` defaults to
`%LOCALAPPDATA%/larp/{data,cache}`. Launchers can override these. Settings retain
unknown lines, comments, old renamed keys, UTF-8 BOM and UTF-16 input support.
`save` currently writes `*.ini.new` then renames. Existing settings export is
version 1 `[larp-settings]`, with validated `[settings]`, `[menu]`, `[controls]`
sections. Profiles must not replace or move legacy configuration.

## Entry-point audit

| Entry | Evidence and actual behavior | Decision |
| --- | --- | --- |
| F10 | `gameinput.rs::menu_poll_state` maps VK 0x79 to `TOGGLE`; `settings/menu.rs::input_with_state` owns visibility, repeat, capture and close swallowing. Classic text UI or `look.rs` painter. | MIGRATE: same state, handler and compositor; open Graphics in the runtime center. |
| F9 | `gameinput.rs::perf_key` and `overlay/perf.rs::poll_key` feed the same edge detector. Cycles Off/Small/Medium. Reports title FPS, generated presentation, frame-time history, tail means, commit, VRAM/pools and PSO counts. | REUSE as compact gameplay HUD; MERGE INTO DEVELOPER SUITE through read-only providers. It is not graphics configuration. |
| F1 | No interface handler in this base. `prompts.rs` mentions Darner F1 bindings and `look.rs` describes visual ancestry; key-name tables accept F1 as a bindable key. | Preserve existing forwarding/binding semantics; no source-backed F1 menu to migrate. |
| F3 | No interface handler in this base. `overlay/painted/canvas.rs` calls its inherited design an F3 panel, but F9 is its actual route. F3 is bindable. | Preserve forwarding/binding semantics. Reuse actual F9 diagnostics. |
| F7/F8 | Release F7 first person; diagnostics builds reserve F7 capture and F8 pass recording. Release F8 also participates in vehicle camera control. | REUSE existing controls; do not add overlay roots. |
| Controller | View+Menu or LB+RB+View opens F10; d-pad/stick, A/B, shoulders, X/Y navigate/reset. | REUSE and add domain navigation within the same capture lifecycle. |
| Title pause/main menu | No safe menu-extension API or registered ARGENLARP action exists in the title hooks. | DEFER native title-menu injection; document shortcut/chord access and provide Home within the runtime shell. |
| Trainer | `apps/larp/src/mods.rs` loads optional external modules; `gameinput/menu_share` exchanges buttons through an optional trainer memory page. No typed spawn/resolve/delete API. | Preserve; do not treat an external DLL as an engine spawn service. |

## Complete F10 inventory

The authoritative per-setting inventory is `larp-game/src/settings.rs::SETTINGS`;
the table below assigns every existing family, including experimental fields.
No keys are removed or renamed by the interface migration.

| Existing keys / actions | Real destination and application | Migration classification |
| --- | --- | --- |
| `resolution` (7 fixed sizes) | Title output fields + initial presenter size; next start only. These are renderer sizes, not enumerated monitor refresh modes. | MERGE INTO GRAPHICS CENTER; retain restart requirement. |
| `frame_rate`, `gamma`, `motion_blur_limit`, `motion_blur_scale` | Title settings manager, `When::Now`. | REUSE |
| `sync_interval`, `scaling_mode`, `taa`, `motion_blur` | Title fields, `When::Reset`; sync interval is a title field, not proof of DXGI VSync. | REUSE; explain actual scope. |
| `upscaler`, `upscaler_mode` | `dlss::ask_upscaler/ask_scale`, frame reset when hooked, otherwise next start. DLSS/FSR/DittoSR providers. | MIGRATE; preserve runtime status and failure/fallback text. |
| `upscaler_sharpening`, `exposure` | `sharpen::ask`, `planes::ask_exposure`, live. | REUSE |
| `frame_generation`, `frame_generator` | `dlssfg::ask/ask_generator`, live request; 2x–6x exists, provider-specific limits remain in engine. | MIGRATE; never equate request with active frames. |
| `reflex`, `texture_detail` | `reflex::set`, `cardmem::ask_texture_drop`, live. | REUSE |
| `nvapi_cvv` | Device-start allocation backend only. | MIGRATE; next start. |
| `hud_placement`, `hud_scale` | `hud_layout` setters, special frame-reset/restart gating for virtual HUD. | MIGRATE into Interface. |
| `first_person`, `language` | Existing first-person hook / i18n runtime setter. | MERGE into Controls / Interface. |
| `desired_fps`, `graphics_quality_preset`, `texture_quality`, `sharpen_intensity` | Existing field writes but definitions explicitly say no reader found. | REDESIGN as clearly marked legacy experiments; no new quality claims. |
| `directional_shadow_quality`, `global_illumination_quality`, `lighting_quality`, `local_shadow_quality`, `mirror_quality`, `particle_quality`, `reflection_quality`, `subsurface_scatter_quality`, `tessellation`, `volumetrics_quality`, `water_quality` | Existing untested field definitions; Now/Reset as declared. | MIGRATE into Experimental, not validated quality presets. |
| `async_compute_enabled`, `alpha_transmission`, `bvh_quality`, `damage_models_enabled`, `decal_quality`, `decoration_texture_shift`, `deepsurface_quality`, `directional_screen_space_shadow_quality`, `fur_display_quality`, `hair_gpu_memory_budget`, `hair_simulation_quality` | Existing untested title fields. | MIGRATE into Experimental. |
| `grass_lod`, `object_detail_distance`, `texture_distance_all`, `texture_distance_high_mat`, `texture_distance_medium_mat`, `texture_distance_low_mat`, `texture_distance_buildings`, `texture_distance_objects`, `texture_distance_hd_models`, `texture_distance_lone_hd`, `texture_distance_distant`, `texture_distance_far_1`–`texture_distance_far_4`, `small_cull_threshold`, `texture_upgrades_a_frame`, `texture_streaming_quality`, `lens_flares_screen_res_div_exponent`, `people_texture_limit`, `people_props_texture_limit`, `pom_quality` | Existing untested fields and renamed-key compatibility in `settings/file.rs`. | MIGRATE into Experimental; preserve aliases. |
| `rt_directional_shadows`, `rt_local_shadows`, `rt_lod_light_shadows`, `rt_dynamic_shadows`, `shadow_alpha_shadow_quality`, `shadow_alpha_tinted_shadows`, `shadow_grass_shadows`, `shadow_long_shadows`, `shadow_particle_shadows`, `shadow_soft_shadows`, `ssro_sample_count` | Existing untested fields. Hardware DXR capability does not prove effect activity. | MIGRATE into Experimental; no generic RT slider. |
| `transfer_queues_enabled`, `tree_quality`, `tree_tessellation_enabled`, `imposter_quality`, `vehicle_lod_bias`, `vehicle_texture_limit`, `vehicle_hd_count`, `volumetrics_lighting_quality`, `volumetrics_raymarch_resolution_unclamped`, `water_lighting_quality`, `water_reflection_res_x`, `water_reflection_res_y`, `water_reflection_ssr`, `water_simulation_quality`, `water_surface_wave_sim_quality`, `water_tessellation_quality`, `weapon_texture_limit`, `world_height_shadow_quality`, `map_msaa`, `vrs_enabled`, `timecycle_quality`, `texture_level_bias` | Existing untested fields. | MIGRATE into Experimental. |
| Display mode, stretch, console | `extra::STARTS`: live posted Windowed/Borderless; stretch and console next start. | REDESIGN window mode with confirmation/rollback; preserve others. |
| Stream/card budgets, shader heap | Existing startup budgets; NVIDIA heap invokes fixed `nv-profile` with Windows elevation. | MIGRATE; label restart/elevation, retain allowlisted action. |
| Performance preset + restore | Only two proven tradeoffs: upscaler ultra-performance and two coarser streamed mips; prior values saved. | MIGRATE into staged, reversible profile workflow. |
| FG backend, MFG unlocker | Startup selection of existing integration. | MIGRATE, restart labels. |
| Overlay size/start size, scale, corner, opacity, color, small detail, advisor | Existing `overlay::perf/panels` setters and startup options. | MERGE INTO DEVELOPER SUITE / Interface. |
| Controls profile, enable, sensitivity, invert Y/wheel, auto-center, keyboard driving, all key bindings, reset | `controls.ini` and live input APIs; some camera/driving paths need hooks/restart. | REUSE; preserve full binding editor within shell. |
| Classic/new style, background opacity, text size | `menu_style.ini`; painter layout only. | REDESIGN branding/navigation; retain old style as same-root fallback. |
| Export/import | Existing validated v1 export, asynchronous native file picker, bounded post-dialog release. | REUSE legacy format and safe parsing; graphics profiles contain only graphics keys. |
| Restart | Fixed executable and same argument vector, two-press confirmation. | REUSE |

## Feature matrix and prioritization

Status here describes the audited base, before implementation. Validation outcomes
belong in the separate engineering report.

| Feature | Category | Existing support / required API | Dependencies | Complexity | Risk | Expected overhead | Base status | Recommendation | Validation |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Unified navigation/theme | UI | `Menu`, owned `View`, GDI painter, overlay middle slot | input + overlay | Medium | Low | repaint on change | Separate classic/new settings looks | Implement | navigation + raster tests, runtime launch |
| Focus, capture, controller | UI | bounded Swallow, mouse handoff, pad mapping | GameInput | Medium | Medium | reuse poll | Implemented | Reuse | existing input regressions + domain tests |
| Staged graphics apply/cancel/defaults | Graphics | `Opt`, `When`, `ours`, title queue | settings manager | Medium | Medium | no frame work until apply | Immediate per-row file writes | Implement | validation, save failure, queue tests |
| Named graphics profiles | Graphics | existing INI/parser and stable setting IDs | data directory + worker | Medium | Low | bounded file jobs only on request | Share file only | Implement | version/limits/roundtrip/invalid tests |
| Window mode confirmation | Graphics | `set_borderless` posts window thread | Win32 | Medium | Medium | timer while confirmation active | Immediate unconfirmed | Implement | timeout/reject/failure + runtime |
| Live resolution/refresh/HDR/adapter selection | Graphics | no safe resize/mode transaction | presenter/title reset | High | High | resource recreation | Startup output sizes only | Defer | requires new lifecycle + hardware QA |
| Upscaling/FG/Reflex | Graphics | real setters and status strings | initialized providers | Medium | Medium | existing engine paths | Implemented | Reuse | status/request distinction, game test |
| Texture detail | Graphics | mip-drop setter/status | cardmem + streaming | Low | Medium | existing streaming | Implemented | Reuse | pending/apply tests + game |
| RT/shadow quality presets | Graphics | experimental fields; effect unverified | title rendering + DXR | High | High | unknown | Untested | Defer presets | visual A/B on each setting |
| Engine overview | Developer | initialized host, build metadata, capability queries | DXGI/D3D12 | Medium | Low | cached read-only snapshots | Mostly log only | Implement | no device initialization on inspection |
| CPU/GPU/RAM/VRAM | Performance | performance CSV, host memory account, F9 | OS + existing counters | Medium | Low | sample at human-readable intervals | Existing counters | Reuse | missing data, labels, snapshot tests |
| Frame graph/P95/P99 | Performance | existing F9 frame sampler | present timestamps | Medium | Low | bounded history | Graph and tail means | Reuse graph; defer new sampler | do not rename tail means percentiles |
| Shader metadata/search | Developer | shared Shader table, OnceLock translation result | pipeline | Medium | Low | bounded try-lock snapshot on demand | Private retained metadata | Implement | never calls translated()/cache reads |
| PSO metadata/filter | Developer | shared Pending table, queue state/OnceLock | pipeline workers | Medium | Low | bounded try-lock snapshot on demand | Private retained metadata | Implement | never calls ready()/make() or waits |
| Resource pools | Developer | `hostmem::now` | allocator budget counters | Low | Low | fixed-size counters | In F9 | Implement | no resource readback |
| Individual resource registry | Developer | no complete lifetime-safe registry | resource lifetime tracking | High | Medium | registry cost | Incomplete | Defer | requires ownership/lifetime design |
| Streaming | Developer | `dstorage::memory_profile` | scheduler | Low | Low | sampled queue counts | CSV/debug logs | Reuse | no worker init from inspection |
| Diagnostic console/export | Developer | tracing subscriber | bounded event store | Medium | Low | bounded warning/error retention | stderr only | Implement | bounded buffer, filtering, export |
| Shell/native execution console | Developer | no safe need | OS | High | High | arbitrary | Absent | Reject | no unrestricted string execution |
| Entity model catalog | Mod | no resolvable model enumeration API | title assets/runtime | High | High | unknown | Absent | Defer | discover model/availability contract first |
| Entity spawn/delete/ownership | Mod | vehicle reads only; no supported create/delete service | title main thread + streaming | High | High | unknown | Absent | Defer | real handles and lifecycle required |
| Placement/undo/presets | Mod | no supported transforms or serialization | entity service | High | High | unknown | Absent | Defer | depends on real spawn ownership |
| Weather/time/free camera | Mod | no supported safe APIs; first-person toggle exists | title world state | High | High | unknown | Absent except first person | Defer; reuse first person | runtime contract first |
| Original installation/cache writes | Safety | existing isolated Config policy | launcher config | Low | High | none | Policy exists | Reject destinations | isolated validation directories |

## Product design and implementation sequence

Use graphite surfaces, pale blue accent, warm amber for pending/restart states,
Segoe UI/Bahnschrift text, compact rows and explicit requested/runtime labels.
Keyboard navigation and panel opening remain immediate. No decorative motion,
new rendering backend, crates, environment flags, or assets are needed.

One shell: Home; Graphics (Display, Upscaling, Frames, Memory, Profiles);
Developer (Overview, Performance, Shaders, Pipelines, Resources, Streaming,
Events); Controls (existing full bindings and devices); Interface; Experimental
(existing unverified field families, clearly labelled). Hide unavailable actions
or explain their actual unavailable state. Do not add an empty World/Spawn page.

1. Keep existing `settings::State`, input handler, middle overlay slot and GDI
   drawing helpers. Make F10 open Graphics in the unified shell. Preserve F9 HUD.
2. Add a validated pending graphics transaction, persistence-before-publication,
   cancel/default/category reset, and versioned bounded profiles. Preserve INI
   comments/unknown lines and existing export compatibility.
3. Add a window-mode confirmation state with timed rollback on an independent
   worker; confirmation must not depend on the title polling during a stall.
   Resolution remains restart-only because no valid live path exists.
4. Expose bounded read-only diagnostics with try-lock enumeration, no lazy
   device creation, no translation/PSO work triggered by opening a page. Reuse
   existing counters. Retain bounded warning/error events, not every trace.
5. Add regressions for transactions, profiles, navigation, bounded inspection,
   unavailable providers and rollback. Run required workspace checks.
6. Launch using isolated ARGENLARP data/cache/log folders outside source and
   outside the original installation. Report failures and missing runtime SDKs
   honestly; never clear existing caches. Measure only what actually runs.

## Baseline

Windows 10 Pro 10.0.19045; NVIDIA RTX 5060 Ti, driver 32.0.16.2147;
32,569 MiB visible physical RAM. Rust 1.98.1 MSVC. Source baseline
`cargo test -p larp-hle --lib`: **312 passed, 0 failed, 11 ignored**, test
execution 2.33 s, initial compile 90 s. This is an automated baseline, not a
gameplay frame-time baseline. No in-game or UI overhead numbers exist yet.

Known limitations before implementation: no safe title-menu-extension API,
no supported entity spawn/delete/model service, output resize is startup-only,
several old quality fields have no proven effect, individual resource ownership
and per-shader timing are not fully retained. These are engineering blockers,
not reasons to draw nonfunctional controls.
