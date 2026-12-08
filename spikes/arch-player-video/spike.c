// SPDX-License-Identifier: GPL-2.0-or-later
// Arch Player video spike (throwaway): libmpv render API on GLES inside an
// SDL2 window, with a rectangle drawn over the video every frame as the
// stand-in for the app's controls. Usage: spike FILE [SECONDS]
// Prints: hwdec=<name> frames=<n> drops=<n> decoder_drops=<n>
#include <SDL2/SDL.h>
#include <GLES2/gl2.h>
#include <mpv/client.h>
#include <mpv/render_gl.h>
#include <stdio.h>
#include <stdlib.h>

static Uint32 wake_event;
static void on_update(void *ctx) { (void)ctx; SDL_Event e = {.type = wake_event}; SDL_PushEvent(&e); }
static void *get_proc(void *ctx, const char *name) { (void)ctx; return SDL_GL_GetProcAddress(name); }

int main(int argc, char **argv)
{
	if (argc < 2) return 2;
	int secs = argc > 2 ? atoi(argv[2]) : 30;
	SDL_SetHint(SDL_HINT_VIDEODRIVER, "wayland");
	if (SDL_Init(SDL_INIT_VIDEO | SDL_INIT_EVENTS) != 0) { fprintf(stderr, "sdl: %s\n", SDL_GetError()); return 1; }
	SDL_GL_SetAttribute(SDL_GL_CONTEXT_PROFILE_MASK, SDL_GL_CONTEXT_PROFILE_ES);
	SDL_GL_SetAttribute(SDL_GL_CONTEXT_MAJOR_VERSION, 2);
	SDL_GL_SetAttribute(SDL_GL_CONTEXT_MINOR_VERSION, 0);
	SDL_Window *w = SDL_CreateWindow("spike", 0, 0, 0, 0, SDL_WINDOW_OPENGL | SDL_WINDOW_FULLSCREEN_DESKTOP);
	if (!w) { fprintf(stderr, "window: %s\n", SDL_GetError()); return 1; }
	SDL_GLContext gl = SDL_GL_CreateContext(w);
	if (!gl) { fprintf(stderr, "gl: %s\n", SDL_GetError()); return 1; }
	SDL_GL_SetSwapInterval(1);

	mpv_handle *mpv = mpv_create();
	mpv_set_option_string(mpv, "vo", "libmpv");
	mpv_set_option_string(mpv, "hwdec", "auto-safe");
	mpv_set_option_string(mpv, "terminal", "no");
	if (mpv_initialize(mpv) < 0) return 1;
	mpv_opengl_init_params gp = {.get_proc_address = get_proc};
	int adv = 1;
	mpv_render_param params[] = {
		{MPV_RENDER_PARAM_API_TYPE, (void *)MPV_RENDER_API_TYPE_OPENGL},
		{MPV_RENDER_PARAM_OPENGL_INIT_PARAMS, &gp},
		{MPV_RENDER_PARAM_ADVANCED_CONTROL, &adv},
		{0}};
	mpv_render_context *rc;
	if (mpv_render_context_create(&rc, mpv, params) < 0) { fprintf(stderr, "render ctx failed\n"); return 1; }
	wake_event = SDL_RegisterEvents(1);
	mpv_render_context_set_update_callback(rc, on_update, NULL);
	const char *cmd[] = {"loadfile", argv[1], NULL};
	mpv_command(mpv, cmd);

	Uint32 end = SDL_GetTicks() + (Uint32)secs * 1000;
	long frames = 0;
	while (SDL_GetTicks() < end) {
		SDL_Event e;
		if (!SDL_WaitEventTimeout(&e, 100)) continue;
		if (e.type == SDL_QUIT) break;
		if (e.type != wake_event) continue;
		if (!(mpv_render_context_update(rc) & MPV_RENDER_UPDATE_FRAME)) continue;
		int ww, wh;
		SDL_GL_GetDrawableSize(w, &ww, &wh);
		mpv_opengl_fbo fbo = {.fbo = 0, .w = ww, .h = wh};
		int flip = 1;
		mpv_render_param rp[] = {{MPV_RENDER_PARAM_OPENGL_FBO, &fbo}, {MPV_RENDER_PARAM_FLIP_Y, &flip}, {0}};
		mpv_render_context_render(rc, rp);
		glEnable(GL_SCISSOR_TEST);
		glScissor(ww / 10, wh / 20, ww * 8 / 10, wh / 8);
		glClearColor(0.1f, 0.1f, 0.12f, 1.0f);
		glClear(GL_COLOR_BUFFER_BIT);
		glDisable(GL_SCISSOR_TEST);
		SDL_GL_SwapWindow(w);
		mpv_render_context_report_swap(rc);
		frames++;
	}
	char *hw = mpv_get_property_string(mpv, "hwdec-current");
	int64_t drops = 0, ddrops = 0;
	mpv_get_property(mpv, "frame-drop-count", MPV_FORMAT_INT64, &drops);
	mpv_get_property(mpv, "decoder-frame-drop-count", MPV_FORMAT_INT64, &ddrops);
	printf("hwdec=%s frames=%ld drops=%lld decoder_drops=%lld\n", hw ? hw : "none", frames, (long long)drops, (long long)ddrops);
	mpv_free(hw);
	mpv_render_context_free(rc);
	mpv_terminate_destroy(mpv);
	SDL_GL_DeleteContext(gl);
	SDL_DestroyWindow(w);
	SDL_Quit();
	return 0;
}
