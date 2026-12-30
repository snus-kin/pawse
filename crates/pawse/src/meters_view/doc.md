# meters_view

Stereo meters along the bottom of Cover view: one `MetersView` entity, held by `CoverModeView`,
that reads the active target's `SignalTap` and paints the chosen modules side by side.

Not here: the FFT (`spectrum::Analyzer`), loudness, VU, correlation, waveform history and the
scope trigger (`spectrum::meters`), the tap (`audio_output`).

## Files

- `mod.rs` — frame loop, tap hand-over, the feed (analyzer, meters, spectrogram history), `BAR`.
- `paint.rs` — one painter per module and their width shares.
- `settings.rs` — Modules, a description and options per module, Frame rate.

## Behaviour

- Clicking a module gives it the whole bar at `EXPANDED`'s height; clicking again puts the bar
  back. History is kept while the bar is hidden.
- Modules are switched and reordered in settings; `meter_order` holds all of them left to right
  and `meter_hidden` the ones switched off, so a module keeps its place. Per-module options are
  `meter_options`. With none shown there is no bar and the loop does not run.
- The loop ticks on `frame_grid` while anything moves and polls every 250 ms once the tap has
  nothing new and every meter has fallen quiet. It stops metering when nothing was painted for
  a second.
- `tap.read` returns the end position; only frames past the last one seen are metered, so
  loudness and the waveform count each frame once.
- Spectrogram columns are added at a fixed rate, whatever the frame rate.
- The bar is a strip (`stage::Strip`): it runs under the lyrics panel in Full screen, never
  under the queue, and is left out when it would squeeze the cover.
- Multichannel audio is metered on its front left and right only, so LUFS is not the full
  BS.1770 multichannel figure.
