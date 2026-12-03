//! Focused shortcut recording in desktop settings.
use super::{
    PreferenceBinding, Ui,
    controls::{action, hint, quiet_action, title},
    platform_shortcut,
};
use nsh_base::theme;
use nsh_core::{
    keymap::{Key, Keystroke},
    platform::Os,
    prelude::*,
};
use yank_core::Preferences;

const SHORTCUTS: [(&str, PreferenceBinding); 4] = [
    (
        "显示面板快捷键",
        PreferenceBinding {
            get: |p| p.hotkey_show.clone(),
            set: |p, value| p.hotkey_show = value.into(),
        },
    ),
    (
        "队列下一条快捷键",
        PreferenceBinding {
            get: |p| p.hotkey_next.clone(),
            set: |p, value| p.hotkey_next = value.into(),
        },
    ),
    (
        "暂停记录快捷键",
        PreferenceBinding {
            get: |p| p.hotkey_pause.clone(),
            set: |p, value| p.hotkey_pause = value.into(),
        },
    ),
    (
        "悬浮卡片快捷键",
        PreferenceBinding {
            get: |p| p.hotkey_float.clone(),
            set: |p, value| p.hotkey_float = value.into(),
        },
    ),
];

fn shortcut_from_key(event: &KeyEvent, os: Os) -> Option<Keystroke> {
    let modifiers = event.modifiers;
    if event.repeat || !(modifiers.ctrl || modifiers.alt || modifiers.cmd) {
        return None;
    }
    let name = event.key.as_str();
    let physical = event.code.as_str();
    let named = match name {
        " " | "Space" => Some(Key::Char(' ')),
        "Enter" => Some(Key::Enter),
        "Backspace" => Some(Key::Backspace),
        "Delete" => Some(Key::Delete),
        "Insert" => Some(Key::Insert),
        "ArrowUp" => Some(Key::Up),
        "ArrowDown" => Some(Key::Down),
        "ArrowLeft" => Some(Key::Left),
        "ArrowRight" => Some(Key::Right),
        "Home" => Some(Key::Home),
        "End" => Some(Key::End),
        "PageUp" => Some(Key::PageUp),
        "PageDown" => Some(Key::PageDown),
        _ => None,
    };
    let key = if let Some(key) = named {
        key
    } else if let Some(function) = name.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()) {
        ((1..=24).contains(&function)).then_some(Key::F(function))?
    } else {
        // A shifted digit or a key on a non-Latin layout may report a symbol or a control character.
        let character = [
            Some(name),
            physical.strip_prefix("Key"),
            physical.strip_prefix("Digit"),
        ]
        .into_iter()
        .flatten()
        .find_map(|name| match name.as_bytes() {
            [byte] if byte.is_ascii_alphanumeric() => Some(char::from(byte.to_ascii_lowercase())),
            _ => None,
        })?;
        Key::Char(character)
    };
    let stroke = Keystroke { modifiers, key };
    stroke.reserved(os).is_none().then_some(stroke)
}

fn shortcut_value(ui: &Ui, label: &str, read: fn(&Preferences) -> String) -> String {
    ui.preference_drafts
        .with(|drafts| drafts.get(label).cloned())
        .unwrap_or_else(|| ui.prefs.with(read))
}

fn record(ui: &Ui, label: &'static str, event: &KeyEvent) {
    if ui.recording_hotkey.get() != Some(label) {
        return;
    }
    if matches!(event.key.as_str(), "Escape" | "Tab") {
        ui.recording_hotkey.set(None);
        return;
    }
    let Some(stroke) = shortcut_from_key(event, os()) else {
        return;
    };
    if SHORTCUTS.iter().any(|(name, binding)| {
        *name == label
            && Keystroke::parse(&shortcut_value(ui, name, binding.get), os()) == Ok(stroke)
    }) {
        ui.recording_hotkey.set(None);
        return;
    }
    if let Some((other, _)) = SHORTCUTS.iter().find(|(other, binding)| {
        *other != label
            && Keystroke::parse(&shortcut_value(ui, other, binding.get), os()) == Ok(stroke)
    }) {
        ui.notice.set(crate::l10n::message(
            "此组合键已用于{action}。",
            &[("action", crate::l10n::tr(other))],
        ));
        return;
    }
    // Keep platform-primary shortcuts portable in settings.
    let primary = if apple_keys() { "cmd+" } else { "ctrl+" };
    let value = stroke.to_string().replacen(primary, "mod+", 1);
    ui.preference_drafts.update(|drafts| {
        drafts.insert(label, value);
    });
    ui.recording_hotkey.set(None);
}

pub(super) fn preferences(ui: Ui) -> impl IntoElement {
    let recording = ui.recording_hotkey;
    cleanup(move || {
        if recording.get().is_some() {
            recording.set(None);
        }
    });
    let mut fields = super::surface().gap_1().child(title("全局快捷键"));
    for (label, binding) in SHORTCUTS {
        ui.preference_fields.borrow_mut().insert(label, binding);
        let focus = element_ref();
        let read = ui.clone();
        let key_input = ui.clone();
        let clear = ui.clone();
        let can_clear = ui.clone();
        focus.on_focus_out(move || {
            if recording.get() == Some(label) {
                recording.set(None);
            }
        });
        let recorder = view()
            .w(move || {
                px(if window().width.0 >= 850.0 {
                    172.0
                } else {
                    144.0
                })
            })
            .capture_keys(move || {
                if recording.get() == Some(label) {
                    KeyCapture::All
                } else {
                    KeyCapture::None
                }
            })
            .on_key_down(move |event: &KeyEvent| record(&key_input, label, event))
            .child(
                action(
                    move || {
                        if recording.get() == Some(label) {
                            return crate::l10n::tr("请按组合键，Esc 取消");
                        }
                        let value = shortcut_value(&read, label, binding.get);
                        if value.is_empty() {
                            crate::l10n::tr("点击录入快捷键")
                        } else {
                            platform_shortcut(&value)
                        }
                    },
                    false,
                    move || {
                        recording.set(Some(label));
                        focus.focus();
                    },
                )
                .element_ref(&focus)
                .w_full()
                .border_color(move || {
                    if recording.get() == Some(label) {
                        theme().primary
                    } else {
                        theme().border
                    }
                }),
            );
        let clear = quiet_action("清除", move || {
            clear.preference_drafts.update(|drafts| {
                drafts.insert(label, String::new());
            });
            recording.set(None);
        })
        .accessibility_label(move || {
            Some(
                crate::l10n::render(&crate::l10n::message(
                    "清除{action}",
                    &[("action", crate::l10n::tr(label))],
                ))
                .into(),
            )
        })
        .disabled(move || shortcut_value(&can_clear, label, binding.get).is_empty());
        fields = fields.child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_x_3()
                .gap_y_1()
                .py_1()
                .border_b_1()
                .border_color(move || theme().border)
                .child(
                    super::text(crate::l10n::label(label))
                        .text_sm()
                        .flex_1()
                        .min_w(px(106.0)),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .flex_shrink_0()
                        .gap_1()
                        .child(recorder)
                        .child(clear),
                ),
        );
    }
    fields.child(
        view()
            .pt_2()
            .child(hint("选择快捷键后按下组合键。清除可停用快捷键。")),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::keymap::Modifiers;

    #[test]
    fn accepts_shifted_digits_and_non_latin_keys_from_native_windows_events() {
        let mut event = KeyEvent::default();
        event.modifiers = Modifiers {
            ctrl: true,
            shift: true,
            ..Modifiers::default()
        };
        event.key = "!".into();
        event.code = "Digit1".into();
        assert_eq!(
            shortcut_from_key(&event, Os::Windows),
            Keystroke::parse("ctrl+shift+1", Os::Windows).ok()
        );
        event.key = "Ф".into();
        event.code = "KeyA".into();
        assert_eq!(
            shortcut_from_key(&event, Os::Windows),
            Keystroke::parse("ctrl+shift+a", Os::Windows).ok()
        );
        event.repeat = true;
        assert_eq!(shortcut_from_key(&event, Os::Windows), None);
    }
}
