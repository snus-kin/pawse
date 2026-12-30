use gpui::{Anchor, App, Div, ParentElement, SharedString, Styled, div, px};
use gpui_component::{
    Disableable, Icon, Selectable, Sizable,
    button::{Button, ButtonGroup, ButtonVariants},
    h_flex,
    popover::Popover,
    switch::Switch,
    v_flex,
};
use ui_components::settings::{SettingField, SettingGroup, SettingItem};
use ui_resources::i18n::spectrum_strings;

use crate::settings_store::{
    MeterModule, MeterOptions, SettingsStore, SpectrumFrameRate, SpectrumSmoothing, SpectrumTilt,
    notify_save_error,
};

const TILTS: [SpectrumTilt; 3] = [
    SpectrumTilt::Off,
    SpectrumTilt::Gentle,
    SpectrumTilt::Standard,
];
const FRAME_RATES: [SpectrumFrameRate; 3] = [
    SpectrumFrameRate::HighRefresh,
    SpectrumFrameRate::Smooth,
    SpectrumFrameRate::Efficient,
];
const SMOOTHINGS: [SpectrumSmoothing; 4] = [
    SpectrumSmoothing::Third,
    SpectrumSmoothing::Sixth,
    SpectrumSmoothing::Twelfth,
    SpectrumSmoothing::Auto,
];

fn module_label(module: MeterModule) -> &'static str {
    match module {
        MeterModule::Waveform => "Waveform",
        MeterModule::Spectrogram => "Spectrogram",
        MeterModule::Spectrum => "Spectrum",
        MeterModule::Stereometer => "Stereo",
        MeterModule::Loudness => "Loudness",
        MeterModule::Vu => "VU",
        MeterModule::Oscilloscope => "Scope",
    }
}

/// The gear that opens one module's description and options.
fn gear(module: MeterModule) -> Popover {
    let ix = module as usize;
    Popover::new(("meter-settings", ix))
        .anchor(Anchor::TopRight)
        .trigger(
            Button::new(("meter-gear", ix))
                .xsmall()
                .ghost()
                .icon(Icon::default().path("icons/settings.svg")),
        )
        .content(move |_, _, cx| {
            v_flex()
                .w(px(320.))
                .gap_2()
                .child(div().text_sm().child(module_label(module)))
                .child(div().text_xs().child(module_about(module)))
                .child(module_options(module, cx))
        })
}

/// A row for each module, in bar order.
fn module_list(cx: &App) -> Div {
    let store = cx.global::<SettingsStore>();
    let (order, shown) = (store.meter_order(), store.meter_modules());
    let mut list = v_flex().gap_1();
    for (at, module) in order.iter().copied().enumerate() {
        let on = shown.contains(&module);
        let ix = module as usize;
        let arrow = |id: &'static str, label: &'static str, left: bool, enabled: bool| {
            Button::new((id, ix))
                .xsmall()
                .ghost()
                .label(label)
                .disabled(!enabled)
                .on_click(move |_, _, cx| {
                    let store = cx.global_mut::<SettingsStore>();
                    if let Err(e) = store.move_meter_module(module, left) {
                        notify_save_error(cx, e);
                    }
                })
        };
        list = list.child(
            h_flex()
                .gap_2()
                .items_center()
                .justify_end()
                .child(div().text_sm().child(module_label(module)))
                .child(gear(module))
                .child(arrow("meter-left", "\u{2191}", true, at > 0))
                .child(arrow(
                    "meter-right",
                    "\u{2193}",
                    false,
                    at + 1 < order.len(),
                ))
                .child(
                    Switch::new(("meter-on", ix))
                        .checked(on)
                        .on_click(move |_, _, cx| {
                            let store = cx.global_mut::<SettingsStore>();
                            if let Err(e) = store.toggle_meter_module(module) {
                                notify_save_error(cx, e);
                            }
                        }),
                ),
        );
    }
    list
}

fn tilt_label(tilt: SpectrumTilt) -> SharedString {
    match tilt {
        SpectrumTilt::Off => spectrum_strings().tilt_off.clone(),
        SpectrumTilt::Gentle => SharedString::new_static("3 dB"),
        SpectrumTilt::Standard => SharedString::new_static("4.5 dB"),
    }
}

fn smoothing_label(smoothing: SpectrumSmoothing) -> SharedString {
    match smoothing {
        SpectrumSmoothing::Auto => SharedString::new_static("1/24"),
        SpectrumSmoothing::Third => SharedString::new_static("1/3"),
        SpectrumSmoothing::Sixth => SharedString::new_static("1/6"),
        SpectrumSmoothing::Twelfth => SharedString::new_static("1/12"),
    }
}

fn frame_rate_label(rate: SpectrumFrameRate) -> SharedString {
    match rate {
        SpectrumFrameRate::HighRefresh => SharedString::new_static("120 fps"),
        SpectrumFrameRate::Smooth => SharedString::new_static("60 fps"),
        SpectrumFrameRate::Efficient => SharedString::new_static("30 fps"),
    }
}

fn choice<T: Copy + PartialEq + 'static>(
    id: &'static str,
    options: &'static [T],
    current: T,
    label: fn(T) -> SharedString,
    save: fn(&mut SettingsStore, T) -> anyhow::Result<()>,
) -> ButtonGroup {
    let mut group = ButtonGroup::new(id).small();
    for (ix, &option) in options.iter().enumerate() {
        group = group.child(
            Button::new((id, ix))
                .label(label(option))
                .selected(option == current),
        );
    }
    group.on_click(move |clicks: &Vec<usize>, _, cx| {
        let Some(&option) = clicks.first().and_then(|&ix| options.get(ix)) else {
            return;
        };
        if let Err(e) = save(cx.global_mut::<SettingsStore>(), option) {
            notify_save_error(cx, e);
        }
    })
}

/// One labelled set of choices for a module's option.
fn option<T: Copy + PartialEq + 'static>(
    id: &'static str,
    label: &'static str,
    choices: &'static [(T, &'static str)],
    current: T,
    set: fn(&mut MeterOptions, T),
) -> Div {
    let mut group = ButtonGroup::new(id).small();
    for (ix, &(value, name)) in choices.iter().enumerate() {
        group = group.child(Button::new((id, ix)).label(name).selected(value == current));
    }
    let group = group.on_click(move |clicks: &Vec<usize>, _, cx| {
        let Some(&(value, _)) = clicks.first().and_then(|&ix| choices.get(ix)) else {
            return;
        };
        let store = cx.global_mut::<SettingsStore>();
        let mut options = store.meter_options();
        set(&mut options, value);
        if let Err(e) = store.set_meter_options(options) {
            notify_save_error(cx, e);
        }
    });
    labelled(label, group)
}

fn labelled(label: impl Into<SharedString>, control: ButtonGroup) -> Div {
    h_flex()
        .gap_2()
        .items_center()
        .justify_end()
        .child(div().text_xs().child(label.into()))
        .child(control)
}

fn module_options(module: MeterModule, cx: &App) -> Div {
    let store = cx.global::<SettingsStore>();
    let o = store.meter_options();
    let column = v_flex().gap_1().items_end();
    match module {
        MeterModule::Waveform => column
            .child(option(
                "waveform-colour",
                "Colour",
                &[(true, "Frequency"), (false, "Theme")],
                o.waveform_bands,
                |o, v| o.waveform_bands = v,
            ))
            .child(option(
                "waveform-zoom",
                "Zoom",
                &[(2, "1x"), (3, "1.5x"), (6, "3x")],
                o.waveform_zoom,
                |o, v| o.waveform_zoom = v,
            )),
        MeterModule::Spectrogram => column
            .child(option(
                "spectrogram-buckets",
                "Buckets",
                &[(64, "64"), (128, "128"), (192, "192")],
                o.spectrogram_buckets,
                |o, v| o.spectrogram_buckets = v,
            ))
            .child(option(
                "spectrogram-column",
                "Column width",
                &[(1, "1 px"), (2, "2 px"), (4, "4 px")],
                o.spectrogram_column,
                |o, v| o.spectrogram_column = v,
            )),
        MeterModule::Spectrum => column
            .child(labelled(
                "Bucket (octaves)",
                choice(
                    "spectrum-smoothing",
                    &SMOOTHINGS,
                    store.spectrum_smoothing(),
                    smoothing_label,
                    SettingsStore::set_spectrum_smoothing,
                ),
            ))
            .child(labelled(
                spectrum_strings().tilt.clone(),
                choice(
                    "spectrum-tilt",
                    &TILTS,
                    store.spectrum_tilt(),
                    tilt_label,
                    SettingsStore::set_spectrum_tilt,
                ),
            ))
            .child(option(
                "spectrum-peaks",
                "Peak line",
                &[(true, "On"), (false, "Off")],
                o.spectrum_peaks,
                |o, v| o.spectrum_peaks = v,
            )),
        MeterModule::Stereometer => column.child(option(
            "stereo-scale",
            "Scale",
            &[(false, "Boosted"), (true, "Linear")],
            o.stereo_linear,
            |o, v| o.stereo_linear = v,
        )),
        MeterModule::Loudness => column.child(option(
            "loudness-floor",
            "Bar floor",
            &[(-24, "-24 dB"), (-48, "-48 dB"), (-72, "-72 dB")],
            o.loudness_floor_db,
            |o, v| o.loudness_floor_db = v,
        )),
        MeterModule::Vu => column
            .child(option(
                "vu-rise",
                "Needle",
                &[
                    (300, "Standard"),
                    (600, "Slow"),
                    (1200, "Slower"),
                    (2000, "Heavy"),
                ],
                o.vu_rise_ms,
                |o, v| o.vu_rise_ms = v,
            ))
            .child(option(
                "vu-reference",
                "0 VU at",
                &[(-18, "-18 dBFS"), (-14, "-14"), (-9, "-9"), (-6, "-6")],
                o.vu_reference_db,
                |o, v| o.vu_reference_db = v,
            )),
        MeterModule::Oscilloscope => column
            .child(option(
                "scope-persistence",
                "Persistence",
                &[(0, "Off"), (100, "Short"), (250, "Medium"), (600, "Long")],
                o.scope_persistence_ms,
                |o, v| o.scope_persistence_ms = v,
            ))
            .child(option(
                "scope-sweeps",
                "Sweeps",
                &[(10, "10/s"), (30, "30/s"), (60, "60/s")],
                o.scope_sweeps,
                |o, v| o.scope_sweeps = v,
            ))
            .child(option(
                "scope-window",
                "Window",
                &[(10, "10 ms"), (20, "20 ms"), (40, "40 ms")],
                o.scope_ms,
                |o, v| o.scope_ms = v,
            )),
    }
}

fn module_about(module: MeterModule) -> &'static str {
    match module {
        MeterModule::Waveform => {
            "The signal's shape scrolling past. Colour shows lows red, mids green, highs blue."
        }
        MeterModule::Spectrogram => "Frequency over time: low at the bottom, brighter is louder.",
        MeterModule::Spectrum => {
            "How loud each frequency is right now, bass on the left. The thin line holds peaks."
        }
        MeterModule::Stereometer => {
            "Stereo width: mono draws a vertical line. The marker below shows phase correlation."
        }
        MeterModule::Loudness => {
            "Peak bars for left and right, with momentary (M) and short-term (S) LUFS."
        }
        MeterModule::Vu => {
            "Needles showing average level, slower than peaks, like an analogue desk."
        }
        MeterModule::Oscilloscope => {
            "A close-up of the waveform, triggered so that steady tones stand still."
        }
    }
}

pub fn settings_group() -> SettingGroup {
    let s = spectrum_strings();
    SettingGroup::new()
        .title(s.title.clone())
        .description(s.about.clone())
        .item(SettingItem::new(
            s.modules.clone(),
            SettingField::render(|_window, cx: &mut App| module_list(cx)),
        ))
        .item(
            SettingItem::new(
                s.frame_rate.clone(),
                SettingField::render(|_window, cx: &mut App| {
                    let current = cx.global::<SettingsStore>().spectrum_frame_rate();
                    h_flex().items_center().justify_end().child(choice(
                        "spectrum-frame-rate",
                        &FRAME_RATES,
                        current,
                        frame_rate_label,
                        SettingsStore::set_spectrum_frame_rate,
                    ))
                }),
            )
            .description(s.frame_rate_desc.clone()),
        )
}
