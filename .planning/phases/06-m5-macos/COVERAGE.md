# API Coverage — libmpv render API (Phase 6 Round A)

> Full coverage by default. Opt-outs are explicit, reasoned decisions. The detector fired on "Apple SDK" (a build requirement, not a service); the one API surface Round A newly integrates is libmpv's render API (render.h, render_gl.h) for the macOS player of 06-06 and 06-07. No external web service is integrated in Round A.

| capability | decision | reason |
|---|---|---|
| mpv_render_context_create | INTEGRATE | |
| mpv_render_context_set_update_callback | INTEGRATE | |
| mpv_render_context_update | INTEGRATE | |
| mpv_render_context_render | INTEGRATE | |
| mpv_render_context_report_swap | INTEGRATE | |
| mpv_render_context_free | INTEGRATE | |
| MPV_RENDER_PARAM_API_TYPE opengl | INTEGRATE | |
| MPV_RENDER_PARAM_OPENGL_INIT_PARAMS | INTEGRATE | |
| MPV_RENDER_PARAM_OPENGL_FBO | INTEGRATE | |
| MPV_RENDER_PARAM_FLIP_Y | INTEGRATE | |
| MPV_RENDER_PARAM_API_TYPE sw (SW_SIZE, SW_FORMAT, SW_STRIDE, SW_POINTER) | OPT-OUT | conditional: added only when 06-PROBE.md finds no OpenGL context on macos-latest (06-07 Task 3) |
| mpv_render_context_set_parameter | OPT-OUT | not needed: Round A sets no runtime parameter (ICC profile, ambient light) on macOS |
| mpv_render_context_get_info | OPT-OUT | not needed: frames are drawn when mpv signals them; the next frame time is not used |
| MPV_RENDER_PARAM_ADVANCED_CONTROL | OPT-OUT | not needed: one view per renderer, mpv's default threading is enough |
| MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME | OPT-OUT | not needed: the default (render blocks until the frame's time) is what a wallpaper wants |
| MPV_RENDER_PARAM_DEPTH, ICC_PROFILE, AMBIENT_LIGHT | OPT-OUT | not needed in Round A: colour management on macOS is a real-Mac item, revisited with the real GPU |
| SMAppService.agent(plistName:) register, unregister, status (Round B, 06-23) | INTEGRATE | |
| SMAppService.statusForLegacyURL (Round B, 06-23) | INTEGRATE | |
| SMAppService.openSystemSettingsLoginItems (Round B) | OPT-OUT | the login items pane is opened by the fixed address of SettingsPane (06-16), which has a fallback when it does not open |
| SMAppService.mainApp, loginItem, daemon (Round B) | OPT-OUT | not needed: Sucrose starts through its own LaunchAgent label (D-07, D-34), needs no helper app and no root daemon |
