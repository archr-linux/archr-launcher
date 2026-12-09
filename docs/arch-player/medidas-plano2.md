# Arch Player, plan 2: measurements

## S08e, visualizer (Task 12)

### Analysis cost (FFT + bands + peaks + beat), per 1/30 s of audio

Measured 2026-12-09 on the PC (release build, AMD Ryzen 9 5900X): one
`Spectrum::push` of 735 samples (1024-point real FFT through a 512-point
complex transform, 32 bands, peaks, kick detector) takes 5.0 µs (p50 over
20 x 1000 pushes; min 4.9, max 5.9). It runs on the capture thread, 30
times a second, never in the frame.

Estimate for the RK3326 (Cortex-A35, in-order, 1.3-1.5 GHz): 15-25 x the
PC's time (about 3 x for the clock, 5-8 x for the narrow in-order core),
so 75-125 µs per push and 2-4 ms of CPU per second, about 0.3 % of one
core. To be replaced by the console numbers below.

### On the consoles (pending)

Step 5 of Task 12: with music playing, ms/frame p50/p95 of S08e for each
style (`ARCH_PLAYER_FRAMES=1`) and the app's CPU, on .14 (libmali and
panfrost) and .16. A style whose p95 exceeds 33 ms on the .14 gets fewer
particles, not a lower frame rate.

| Style | .14 libmali p95 | .14 panfrost p95 | .16 p95 | app CPU |
|---|---|---|---|---|
| 1 Barras e Ondas | | | | |
| 2 Alquimia | | | | |
| 3 Bateria / Pulso | | | | |
| 4 Plenitude | | | | |
| 5 Ambience / Cosmos | | | | |
| 6 Túnel Neon | | | | |
| 7 Chuva Matrix | | | | |
| 8 Chama / Fogo | | | | |
| 9 Prisma 3D | | | | |
| 10 Galáxia Espiral | | | | |
