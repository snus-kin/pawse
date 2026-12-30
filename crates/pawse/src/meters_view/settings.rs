use gpui::{App, Div, ParentElement, SharedString, Styled, div};
use gpui_component::{
    Disableable, Selectable, Sizable,
    button::{Button, ButtonGroup, ButtonVariants},
    h_flex,
    switch::Switch,
    v_flex,
};
use ui_components::settings::{SettingField, SettingGroup, SettingItem};
use ui_resources::i18n::spectrum_strings;

use crate::settings_store::{
    MeterModule, SettingsStore, SpectrumFrameRate, SpectrumSmoothing, SpectrumTilt,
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
    SpectrumSmoothing::Auto,
    SpectrumSmoothing::Third,
    SpectrumSmoothing::Sixth,
    SpectrumSmoothing::Twelfth,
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

/// A row for each module: the shown ones in bar order, then the rest.
fn module_list(cx: &App) -> Div {
    let shown = cx.global::<SettingsStore>().meter_modules();
    let hidden = MeterModule::ALL.into_iter().filter(|m| !shown.contains(m));
    let mut list = v_flex().gap_1();
    for (at, module) in shown.iter().copied().chain(hidden).enumerate() {
        let on = at < shown.len();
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
                .child(arrow("meter-left", "\u{2191}", true, on && at > 0))
                .child(arrow(
                    "meter-right",
                    "\u{2193}",
                    false,
                    on && at + 1 < shown.len(),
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
        SpectrumSmoothing::Auto => spectrum_strings().smoothing_auto.clone(),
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
                s.tilt.clone(),
                SettingField::render(|_window, cx: &mut App| {
                    let current = cx.global::<SettingsStore>().spectrum_tilt();
                    h_flex().items_center().justify_end().child(choice(
                        "spectrum-tilt",
                        &TILTS,
                        current,
                        tilt_label,
                        SettingsStore::set_spectrum_tilt,
                    ))
                }),
            )
            .description(s.tilt_desc.clone()),
        )
        .item(
            SettingItem::new(
                s.smoothing.clone(),
                SettingField::render(|_window, cx: &mut App| {
                    let current = cx.global::<SettingsStore>().spectrum_smoothing();
                    h_flex().items_center().justify_end().child(choice(
                        "spectrum-smoothing",
                        &SMOOTHINGS,
                        current,
                        smoothing_label,
                        SettingsStore::set_spectrum_smoothing,
                    ))
                }),
            )
            .description(s.smoothing_desc.clone()),
        )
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
