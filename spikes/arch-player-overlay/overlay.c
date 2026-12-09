// SPDX-License-Identifier: GPL-2.0-or-later
// Arch Player overlay spike (throwaway): libmpv with vo=gpu (mpv's own
// Wayland window, as start_mplayer.sh) and the app's controls as an overlay
// above it, by one of two mechanisms:
//   plain   no overlay (control)
//   mpvosd  a BGRA bar in /dev/shm composited by mpv itself (overlay-add)
//   layer   a zwlr_layer_shell_v1 surface, layer overlay, anchored bottom
// The bar (100% wide, 28% high) is repainted and re-sent once per second,
// and 10 times per second during a 5 s burst every 20 s (a seek).
// Usage: overlay MODE HWDEC W H FILE
// Prints at exit, one line:
//   mode=<m> hwdec=<reported> ctx=<gpu-context> drops=<frame+decoder at 30 s>
//   tpos10=<s> tpos30=<s> tpos_end=<s> sends=<n>
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>
#include <mpv/client.h>
#include <wayland-client.h>
#include "wlr-layer-shell-unstable-v1-client-protocol.h"

#define SHM_PATH "/dev/shm/archr-player-osd"

static int wake_pipe[2];
static void on_wake(void *ctx) { (void)ctx; char c = 1; (void)!write(wake_pipe[1], &c, 1); }

static double now_s(void)
{
	struct timespec t;
	clock_gettime(CLOCK_MONOTONIC, &t);
	return t.tv_sec + t.tv_nsec / 1e9;
}

/* Paint the bar: a translucent background (premultiplied BGRA), a progress
 * track with its fill, and a row of "clock" blocks that change every update. */
static void paint(uint32_t *px, int w, int h, int stride_px, double t, int n)
{
	const uint32_t bg = 0xb0101010, track = 0xff404040, fill = 0xffe0e0e0, blk = 0xffc0c0c0;
	for (int y = 0; y < h; y++)
		for (int x = 0; x < w; x++)
			px[y * stride_px + x] = bg;
	int ty = h * 2 / 3, th = h / 16 > 2 ? h / 16 : 2, mx = w / 20;
	int fw = (int)((w - 2 * mx) * (t - (long)(t / 60) * 60) / 60.0);
	for (int y = ty; y < ty + th; y++)
		for (int x = mx; x < w - mx; x++)
			px[y * stride_px + x] = x - mx < fw ? fill : track;
	int bs = h / 6, by = h / 6;
	for (int i = 0; i < 8; i++) {
		if (!((n >> i) & 1)) continue;
		int bx = mx + i * (bs + bs / 3);
		for (int y = by; y < by + bs; y++)
			for (int x = bx; x < bx + bs && x < w; x++)
				px[y * stride_px + x] = blk;
	}
}

/* ---- layer-shell state ---- */
struct wl {
	struct wl_display *dpy;
	struct wl_compositor *comp;
	struct wl_shm *shm;
	struct zwlr_layer_shell_v1 *shell;
	struct wl_surface *surf;
	struct zwlr_layer_surface_v1 *ls;
	struct wl_buffer *buf[2];
	uint32_t *mem[2];
	int busy[2];
	int w, h, configured;
};

static void reg_global(void *d, struct wl_registry *r, uint32_t name, const char *iface, uint32_t ver)
{
	struct wl *s = d;
	(void)ver;
	if (!strcmp(iface, wl_compositor_interface.name))
		s->comp = wl_registry_bind(r, name, &wl_compositor_interface, 4);
	else if (!strcmp(iface, wl_shm_interface.name))
		s->shm = wl_registry_bind(r, name, &wl_shm_interface, 1);
	else if (!strcmp(iface, zwlr_layer_shell_v1_interface.name))
		s->shell = wl_registry_bind(r, name, &zwlr_layer_shell_v1_interface, 1);
}
static void reg_remove(void *d, struct wl_registry *r, uint32_t n) { (void)d; (void)r; (void)n; }
static const struct wl_registry_listener reg_l = {reg_global, reg_remove};

static void ls_configure(void *d, struct zwlr_layer_surface_v1 *ls, uint32_t serial, uint32_t w, uint32_t h)
{
	struct wl *s = d;
	zwlr_layer_surface_v1_ack_configure(ls, serial);
	if (w) s->w = w;
	if (h) s->h = h;
	s->configured = 1;
}
static void ls_closed(void *d, struct zwlr_layer_surface_v1 *ls) { (void)d; (void)ls; }
static const struct zwlr_layer_surface_v1_listener ls_l = {ls_configure, ls_closed};

static void buf_release(void *d, struct wl_buffer *b)
{
	struct wl *s = d;
	for (int i = 0; i < 2; i++)
		if (s->buf[i] == b) s->busy[i] = 0;
}
static const struct wl_buffer_listener buf_l = {buf_release};

static int layer_init(struct wl *s, int w, int h)
{
	s->dpy = wl_display_connect(NULL);
	if (!s->dpy) return -1;
	struct wl_registry *r = wl_display_get_registry(s->dpy);
	wl_registry_add_listener(r, &reg_l, s);
	wl_display_roundtrip(s->dpy);
	if (!s->comp || !s->shm || !s->shell) return -1;
	s->surf = wl_compositor_create_surface(s->comp);
	s->ls = zwlr_layer_shell_v1_get_layer_surface(s->shell, s->surf, NULL,
		ZWLR_LAYER_SHELL_V1_LAYER_OVERLAY, "archr-player-osd");
	zwlr_layer_surface_v1_add_listener(s->ls, &ls_l, s);
	zwlr_layer_surface_v1_set_anchor(s->ls, ZWLR_LAYER_SURFACE_V1_ANCHOR_BOTTOM |
		ZWLR_LAYER_SURFACE_V1_ANCHOR_LEFT | ZWLR_LAYER_SURFACE_V1_ANCHOR_RIGHT);
	zwlr_layer_surface_v1_set_size(s->ls, 0, h);
	zwlr_layer_surface_v1_set_exclusive_zone(s->ls, -1);
	wl_surface_commit(s->surf);
	s->w = w; s->h = h;
	while (!s->configured)
		if (wl_display_dispatch(s->dpy) < 0) return -1;
	int stride = s->w * 4, size = stride * s->h;
	int fd = memfd_create("archr-player-osd", MFD_CLOEXEC);
	if (fd < 0 || ftruncate(fd, size * 2) < 0) return -1;
	uint8_t *m = mmap(NULL, size * 2, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
	if (m == MAP_FAILED) return -1;
	struct wl_shm_pool *pool = wl_shm_create_pool(s->shm, fd, size * 2);
	for (int i = 0; i < 2; i++) {
		s->buf[i] = wl_shm_pool_create_buffer(pool, i * size, s->w, s->h, stride, WL_SHM_FORMAT_ARGB8888);
		wl_buffer_add_listener(s->buf[i], &buf_l, s);
		s->mem[i] = (uint32_t *)(m + i * size);
	}
	wl_shm_pool_destroy(pool);
	close(fd);
	return 0;
}

static void layer_send(struct wl *s, double t, int n)
{
	int i = s->busy[0] ? 1 : 0;
	if (s->busy[i]) return; /* compositor holds both: skip this update */
	paint(s->mem[i], s->w, s->h, s->w, t, n);
	wl_surface_attach(s->surf, s->buf[i], 0, 0);
	wl_surface_damage_buffer(s->surf, 0, 0, s->w, s->h);
	wl_surface_commit(s->surf);
	s->busy[i] = 1;
	wl_display_flush(s->dpy);
}

/* ---- mpv overlay-add state ---- */
struct osd { uint32_t *mem; int w, h, y; };

static int osd_init(struct osd *o, int w, int h, int screen_h)
{
	int fd = open(SHM_PATH, O_RDWR | O_CREAT | O_TRUNC, 0600);
	if (fd < 0 || ftruncate(fd, w * h * 4) < 0) return -1;
	o->mem = mmap(NULL, w * h * 4, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
	close(fd);
	if (o->mem == MAP_FAILED) return -1;
	o->w = w; o->h = h; o->y = screen_h - h;
	return 0;
}

static void osd_send(mpv_handle *mpv, struct osd *o, double t, int n)
{
	char x[16], y[16], w[16], h[16], st[16];
	paint(o->mem, o->w, o->h, o->w, t, n);
	snprintf(x, sizeof x, "0");
	snprintf(y, sizeof y, "%d", o->y);
	snprintf(w, sizeof w, "%d", o->w);
	snprintf(h, sizeof h, "%d", o->h);
	snprintf(st, sizeof st, "%d", o->w * 4);
	const char *cmd[] = {"overlay-add", "0", x, y, SHM_PATH, "0", "bgra", w, h, st, NULL};
	mpv_command_async(mpv, 0, cmd);
}

static double get_d(mpv_handle *mpv, const char *p)
{
	double v = -1;
	mpv_get_property(mpv, p, MPV_FORMAT_DOUBLE, &v);
	return v;
}
static int64_t get_i(mpv_handle *mpv, const char *p)
{
	int64_t v = 0;
	mpv_get_property(mpv, p, MPV_FORMAT_INT64, &v);
	return v;
}

int main(int argc, char **argv)
{
	if (argc < 6) { fprintf(stderr, "usage: overlay MODE HWDEC W H FILE\n"); return 2; }
	const char *mode = argv[1], *hwdec = argv[2], *file = argv[5];
	int sw = atoi(argv[3]), sh = atoi(argv[4]), bh = sh * 28 / 100;
	int m_mpv = !strcmp(mode, "mpvosd"), m_layer = !strcmp(mode, "layer");
	if (!m_mpv && !m_layer && strcmp(mode, "plain")) return 2;

	if (pipe2(wake_pipe, O_CLOEXEC | O_NONBLOCK) < 0) return 1;
	mpv_handle *mpv = mpv_create();
	if (!mpv) return 1;
	char geo[32];
	snprintf(geo, sizeof geo, "%dx%d", sw, sh);
	mpv_set_option_string(mpv, "vo", "gpu");
	mpv_set_option_string(mpv, "fullscreen", "yes");
	mpv_set_option_string(mpv, "geometry", geo);
	mpv_set_option_string(mpv, "hwdec", hwdec);
	mpv_set_option_string(mpv, "terminal", "no");
	mpv_set_option_string(mpv, "input-default-bindings", "no");
	if (mpv_initialize(mpv) < 0) { fprintf(stderr, "mpv_initialize failed\n"); return 1; }
	mpv_set_wakeup_callback(mpv, on_wake, NULL);

	struct wl wl = {0};
	struct osd osd = {0};
	if (m_layer && layer_init(&wl, sw, bh) < 0) { fprintf(stderr, "layer init failed\n"); return 1; }
	if (m_mpv && osd_init(&osd, sw, bh, sh) < 0) { fprintf(stderr, "shm failed\n"); return 1; }

	const char *cmd[] = {"loadfile", file, NULL};
	mpv_command(mpv, cmd);

	double t0 = 0, next = 0, tpos10 = -1, tpos30 = -1;
	int64_t drops30 = -1;
	int sends = 0, done = 0;
	char *hw = NULL, *ctx = NULL;
	while (!done) {
		double now = now_s();
		int timeout = 100;
		if (t0 > 0) {
			double t = now - t0;
			if (tpos10 < 0 && t >= 10) tpos10 = get_d(mpv, "time-pos");
			if (tpos30 < 0 && t >= 30) {
				tpos30 = get_d(mpv, "time-pos");
				drops30 = get_i(mpv, "frame-drop-count") + get_i(mpv, "decoder-frame-drop-count");
				hw = mpv_get_property_string(mpv, "hwdec-current");
				ctx = mpv_get_property_string(mpv, "current-gpu-context");
			}
			if (t >= 33) break;
			if ((m_mpv || m_layer) && now >= next) {
				if (m_mpv) osd_send(mpv, &osd, t, sends);
				else layer_send(&wl, t, sends);
				sends++;
				int burst = (long)t % 20 >= 15;
				next = now + (burst ? 0.1 : 1.0);
			}
			if (m_mpv || m_layer) {
				int ms = (int)((next - now_s()) * 1000);
				timeout = ms < 0 ? 0 : ms < 100 ? ms : 100;
			}
		}
		struct pollfd p[2] = {{wake_pipe[0], POLLIN, 0}, {-1, POLLIN, 0}};
		if (m_layer) {
			while (wl_display_prepare_read(wl.dpy) != 0) wl_display_dispatch_pending(wl.dpy);
			wl_display_flush(wl.dpy);
			p[1].fd = wl_display_get_fd(wl.dpy);
		}
		poll(p, 2, timeout);
		if (m_layer) {
			if (p[1].revents & POLLIN) wl_display_read_events(wl.dpy);
			else wl_display_cancel_read(wl.dpy);
			wl_display_dispatch_pending(wl.dpy);
		}
		char drain[64];
		while (read(wake_pipe[0], drain, sizeof drain) > 0) {}
		for (;;) {
			mpv_event *e = mpv_wait_event(mpv, 0);
			if (e->event_id == MPV_EVENT_NONE) break;
			if (e->event_id == MPV_EVENT_PLAYBACK_RESTART && t0 == 0) { t0 = now_s(); next = t0; }
			if (e->event_id == MPV_EVENT_SHUTDOWN || e->event_id == MPV_EVENT_END_FILE) done = 1;
		}
	}
	double tend = get_d(mpv, "time-pos");
	printf("mode=%s hwdec=%s ctx=%s drops=%lld tpos10=%.1f tpos30=%.1f tpos_end=%.1f sends=%d\n",
		mode, hw && *hw ? hw : "no", ctx ? ctx : "-", (long long)drops30, tpos10, tpos30, tend, sends);
	fflush(stdout);
	mpv_free(hw);
	mpv_free(ctx);
	mpv_terminate_destroy(mpv);
	if (m_mpv) unlink(SHM_PATH);
	return 0;
}
