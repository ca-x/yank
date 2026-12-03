//! Native desktop chrome, floating cards, tray and global shortcuts.
mod cursor;

use super::{
    Ui, WriteFormat,
    controls::{action, hint, quiet_action},
};
use crate::worker::{Command, can_simulate_paste};
use base64::Engine;
use nsh_base::theme;
use nsh_core::{
    desktop::{Display, WindowAttributes, WindowFrame, WindowKind, WindowLevel},
    element::desktop as native,
    geometry::Point,
    prelude::*,
};
use yank_core::{Clip, CloseBehavior, WindowStyle};

pub(super) fn install(ui: Ui) {
    if !is_desktop() {
        return;
    }
    let chrome = ui.clone();
    effect(move || {
        let mut attributes = WindowAttributes::default();
        attributes.close_on_press = Some(false);
        attributes.frame = Some(match chrome.prefs.get().window_style {
            WindowStyle::System => nsh_core::desktop::WindowFrameStyle::Default,
            WindowStyle::TrafficLights => nsh_core::desktop::WindowFrameStyle::None,
        });
        native::main_window().set(attributes);
    });
    let close = ui.clone();
    native::main_window().on_close_press(move |event| {
        if event == nsh_core::desktop::CloseReason::System {
            native::quit();
        } else {
            request_close(close.clone());
        }
    });
    let recorder = ui.recording_hotkey;
    native::main_window().on_focus_change(move |focused| {
        if !focused && recorder.get().is_some() {
            recorder.set(None);
        }
    });
    let saved_close = ui.clone();
    effect(move || {
        if let Some(behavior) = saved_close.close_after_save.get()
            && let Some(snapshot) = saved_close.snapshot.get()
        {
            if snapshot.prefs.close_behavior == behavior {
                saved_close.close_after_save.set(None);
                finish_close(behavior);
            } else if !snapshot.error.is_empty() {
                saved_close.close_after_save.set(None);
            }
        }
    });
    let tray_ui = ui.clone();
    effect(move || {
        crate::l10n::language();
        let ui = tray_ui.clone();
        let state = ui.clone();
        let open = ui.clone();
        let pause = ui.clone();
        let queue = ui.clone();
        let settings = ui.clone();
        let floats = ui.clone();
        native::set_tray(Some(
            native::tray()
                .icon(format!(
                    "data:image/png;base64,{}",
                    base64::engine::general_purpose::STANDARD
                        .encode(include_bytes!("../../assets/yank-icon-64.png"))
                ))
                .tooltip(crate::l10n::tr("Yank · 剪贴板历史"))
                .on_click(move |event| {
                    open.tray_anchor.set(event.bounds);
                    show(open.clone());
                })
                .menu([
                    native::MenuItem::new(crate::l10n::tr("打开剪贴板"))
                        .on_select(move || show(state.clone())),
                    native::MenuItem::new(crate::l10n::tr("暂停 / 继续记录")).on_select(
                        move || {
                            let mut p = pause.prefs.get();
                            p.capture = !p.capture;
                            pause.save(p);
                        },
                    ),
                    native::MenuItem::new(crate::l10n::tr("粘贴队列下一条"))
                        .on_select(move || next(queue.clone())),
                    native::MenuItem::new(crate::l10n::tr("关闭全部悬浮卡片")).on_select(
                        move || {
                            let windows: Vec<_> = floats
                                .windows
                                .borrow_mut()
                                .drain()
                                .map(|(_, window)| window)
                                .collect();
                            for window in windows {
                                window.close();
                            }
                            floats.floating.set(Vec::new());
                        },
                    ),
                    native::MenuItem::new(crate::l10n::tr("设置")).on_select(move || {
                        settings.page.set("settings".into());
                        native::main_window().focus();
                    }),
                    native::MenuItem::new(crate::l10n::tr("退出 Yank")).on_select(native::quit),
                ]),
        ));
    });
    let prefs = ui.prefs;
    let shortcuts = computed(move || {
        // Linux's portal reopens the entire shortcut session on every change.
        if os() != nsh_core::platform::Os::Linux && recorder.get().is_some() {
            return None;
        }
        prefs.with(|p| {
            Some([
                p.hotkey_show.clone(),
                p.hotkey_pause.clone(),
                p.hotkey_next.clone(),
                p.hotkey_float.clone(),
            ])
        })
    });
    let state = ui.clone();
    effect(move || {
        native::unregister_all_global_shortcuts();
        let Some([show_key, pause_key, next_key, float_key]) = shortcuts.get() else {
            return;
        };
        let show_ui = state.clone();
        bind(&show_key, move || show(show_ui.clone()), state.clone());
        let pause = state.clone();
        bind(
            &pause_key,
            move || {
                let mut p = pause.prefs.get();
                p.capture = !p.capture;
                pause.save(p);
            },
            state.clone(),
        );
        let queue = state.clone();
        bind(&next_key, move || next(queue.clone()), state.clone());
        let float = state.clone();
        bind(
            &float_key,
            move || {
                float.open_float();
            },
            state.clone(),
        );
    });
}

fn finish_close(behavior: CloseBehavior) {
    match behavior {
        CloseBehavior::Minimize => native::main_window().minimize(),
        CloseBehavior::Quit => native::quit(),
        CloseBehavior::Ask => {}
    }
}

pub(super) fn request_close(ui: Ui) {
    if ui.close_prompting.get() || ui.close_after_save.get().is_some() {
        return;
    }
    match ui.prefs.get().close_behavior {
        CloseBehavior::Ask => {
            ui.close_prompting.set(true);
            let answer = nsh_base::alert_dialog()
                .title(crate::l10n::tr("关闭窗口时怎么做？"))
                .description(crate::l10n::tr(
                    "最小化后继续记录与同步；退出会停止后台任务。选择会被记住，也可在设置中修改。",
                ))
                .cancel("cancel", crate::l10n::tr("取消"))
                .action("minimize", crate::l10n::tr("最小化并继续运行"))
                .destructive("quit", crate::l10n::tr("退出程序"))
                .show();
            spawn(async move {
                let behavior = match answer
                    .await
                    .ok()
                    .and_then(|answer| answer.action)
                    .as_deref()
                {
                    Some("minimize") => Some(CloseBehavior::Minimize),
                    Some("quit") => Some(CloseBehavior::Quit),
                    _ => None,
                };
                ui.close_prompting.set(false);
                if let Some(behavior) = behavior {
                    let mut prefs = ui.prefs.get();
                    prefs.close_behavior = behavior;
                    ui.save(prefs);
                    ui.close_after_save.set(Some(behavior));
                }
            });
        }
        behavior => finish_close(behavior),
    }
}

pub(super) fn title_bar(ui: Ui) -> impl IntoElement {
    let visible = ui.clone();
    when(
        move || visible.prefs.get().window_style == WindowStyle::TrafficLights,
        move || {
            use nsh_core::desktop::WindowControl;
            let mut controls = view().flex_row().items_center().gap_1().window_drag(false);
            for (control, label, mark, token) in [
                (WindowControl::Close, "关闭窗口", "×", "window-close"),
                (
                    WindowControl::Minimize,
                    "最小化窗口",
                    "−",
                    "window-minimize",
                ),
                (
                    WindowControl::Maximize,
                    "最大化或还原窗口",
                    "+",
                    "window-maximize",
                ),
            ] {
                let close = ui.clone();
                controls = controls.child(
                    nsh_base::button()
                        .on_press(move || match control {
                            WindowControl::Close => request_close(close.clone()),
                            WindowControl::Minimize => native::main_window().minimize(),
                            WindowControl::Maximize => {
                                let maximized =
                                    native::main_window().state().is_some_and(|state| {
                                        state.mode == nsh_core::desktop::WindowMode::Maximized
                                    });
                                native::main_window().set_mode(if maximized {
                                    nsh_core::desktop::WindowMode::Normal
                                } else {
                                    nsh_core::desktop::WindowMode::Maximized
                                });
                            }
                        })
                        .accessibility_label(move || {
                            Some(SharedString::from(crate::l10n::tr(label)))
                        })
                        .w(px(36.0))
                        .h(px(36.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(8.0))
                        .hover(|style| style.bg(theme().accent))
                        .active(|style| style.bg(theme().muted))
                        .focus(|style| style.outline(px(2.0)).outline_color(theme().ring))
                        .child(
                            view()
                                .w(px(18.0))
                                .h(px(18.0))
                                .rounded(px(9.0))
                                .items_center()
                                .justify_center()
                                .bg(move || theme().color(token).unwrap_or(theme().primary))
                                .child(super::text(mark).text_xs().text_color(move || {
                                    theme().color("window-symbol").unwrap_or(theme().foreground)
                                })),
                        ),
                );
            }
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .px_3()
                .h(px(44.0))
                .bg(move || theme().secondary)
                .border_b_1()
                .border_color(move || theme().border)
                .window_drag(true)
                .child(controls)
                .child(
                    super::text("yank")
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM),
                )
                .child(view().flex_1())
        },
    )
}

pub(super) fn brand(ui: Ui) -> impl IntoElement {
    let lights = ui.clone();
    let system = ui.clone();
    view()
        .gap_2()
        .window_drag(true)
        .child(when(
            move || lights.prefs.get().window_style == WindowStyle::TrafficLights,
            move || title_bar(ui.clone()),
        ))
        .child(when(
            move || system.prefs.get().window_style != WindowStyle::TrafficLights,
            || {
                super::text("yank")
                    .text_2xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || theme().primary)
            },
        ))
}
fn bind(key: &str, run: impl Fn() + 'static, ui: Ui) {
    if key.trim().is_empty() {
        return;
    }
    let recorder = ui.recording_hotkey;
    let answer = native::register_global_shortcut(key, move || {
        if recorder.get().is_none() {
            run();
        }
    });
    let name = key.to_owned();
    spawn(async move {
        if !answer.await {
            ui.alert.set(crate::l10n::message(
                "全局快捷键 {name} 未获系统授权或已被占用，请在设置中更改。",
                &[("name", super::platform_shortcut(&name))],
            ));
        }
    });
}
pub(super) fn show(ui: Ui) {
    let p = ui.prefs.get();
    let screens = native::displays();
    let (anchor, pointer) = match p.panel_position.as_str() {
        "tray" => (ui.tray_anchor.get(), None),
        "cursor" => (None, cursor::position(&screens)),
        _ => (None, None),
    };
    let main = native::main_window();
    if let Some(frame) = panel_frame(&screens, p.panel_size, &p.panel_position, anchor, pointer) {
        main.set_bounds(frame);
    }
    ui.page.set("history".into());
    main.restore();
    main.focus();
    ui.search_field.focus();
}

pub(super) fn panel_width(size: u32) -> u32 {
    600 + size.min(5) * 120
}

fn panel_frame(
    screens: &[Display],
    panel_size: u32,
    position: &str,
    tray: Option<Bounds<Points>>,
    pointer: Option<Point<Points>>,
) -> Option<WindowFrame> {
    let screen_at = |point| screens.iter().find(|screen| screen.bounds.contains(&point));
    let screen = tray
        .map(|bounds| bounds.center())
        .or(pointer)
        .and_then(screen_at)
        .or_else(|| screens.iter().find(|screen| screen.primary))
        .or_else(|| screens.first())?;
    let area = screen.visible_bounds;
    let width = (panel_width(panel_size) as f32).min(area.size.width.0.max(0.0));
    let height = 680.0f32.min(area.size.height.0.max(0.0));
    let left = area.origin.x.0;
    let top = area.origin.y.0;
    let right = left + area.size.width.0 - width;
    let bottom = top + area.size.height.0 - height;
    let cx = (left + right) / 2.0;
    let cy = (top + bottom) / 2.0;
    let pointer = pointer.filter(|p| screen.bounds.contains(p));
    let (x, y) = match (position, tray, pointer) {
        ("tray", Some(anchor), _) => {
            let below = anchor.origin.y.0 + anchor.size.height.0 + 8.0;
            let y = if below + height <= top + area.size.height.0 {
                below
            } else {
                anchor.origin.y.0 - height - 8.0
            };
            (anchor.center().x.0 - width / 2.0, y)
        }
        ("cursor", _, Some(pointer)) => {
            let beside = |coordinate, start, end, length| {
                const GAP: f32 = 8.0;
                let after = end - coordinate;
                let before = coordinate - start;
                if after >= length + GAP || after >= before {
                    coordinate + GAP
                } else {
                    coordinate - length - GAP
                }
            };
            (
                beside(pointer.x.0, left, right + width, width),
                beside(pointer.y.0, top, bottom + height, height),
            )
        }
        ("top", _, _) => (cx, top),
        ("bottom", _, _) => (cx, bottom),
        ("left", _, _) => (left, cy),
        ("right", _, _) => (right, cy),
        _ => (cx, cy),
    };
    Some(WindowFrame {
        x: Some(px(x.clamp(left, right.max(left)))),
        y: Some(px(y.clamp(top, bottom.max(top)))),
        width: Some(px(width)),
        height: Some(px(height)),
        animated: Some(false),
    })
}

pub(super) fn paste_selected(ui: &Ui, index: Option<usize>, format: WriteFormat) {
    if !is_desktop() {
        return;
    }
    let handled = ui.with_history(|snapshot| {
        let snapshot = snapshot?;
        let selected = ui.selected.get();
        let clip = paste_target(&snapshot.clips, &selected, index)?;
        paste_record(ui, clip, format);
        if !can_simulate_paste() {
            ui.inspect(clip.id.clone());
        }
        Some(())
    });
    if handled.is_none() {
        ui.notice
            .set("没有可粘贴的记录，请等待搜索完成或重新选择。".into());
    }
}

pub(super) fn paste_record(ui: &Ui, clip: &Clip, format: WriteFormat) {
    if is_desktop() {
        if format == WriteFormat::PlainText && clip.text.is_empty() {
            ui.notice.set("这条记录没有可粘贴的纯文本。".into());
            return;
        }
        if can_simulate_paste() {
            native::main_window().hide();
        }
        ui.send(Command::Paste(clip.id.clone(), format));
    }
}

fn paste_target<'a>(clips: &'a [Clip], selected: &str, index: Option<usize>) -> Option<&'a Clip> {
    match index {
        Some(index) => clips.get(index),
        None if selected.is_empty() => clips.first(),
        None => clips.iter().find(|clip| clip.id == selected),
    }
}

pub(super) fn next(ui: Ui) {
    let clip = ui.queue.with(|q| q.first().cloned());
    if let Some(clip) = clip {
        ui.queue_undo.set(Some(clip.clone()));
        ui.queue.update(|q| {
            q.remove(0);
        });
        paste_record(&ui, &clip, WriteFormat::Original);
    } else {
        ui.notice.set("粘贴队列已经用完。".into());
    }
}
pub(super) fn floating(ui: Ui, clip: Clip) {
    if !is_desktop() {
        ui.open_preview();
        return;
    }
    let id = format!("floating:{}", clip.id);
    if let Some(window) = ui.windows.borrow().get(&id).cloned() {
        window.focus();
        return;
    }
    if ui.floating.with(Vec::len) >= 8 {
        ui.notice.set("最多同时打开 8 张悬浮卡片。".into());
        return;
    }
    let close_ui = ui.clone();
    let close_id = id.clone();
    let picture = super::png_url(&clip);
    let label = clip.description.clone();
    let content_ui = ui.clone();
    let mut attributes = WindowAttributes::default();
    attributes.level = Some(WindowLevel::Floating);
    attributes.taskbar = Some(false);
    let card = native::window()
        .id(&id)
        .kind(WindowKind::Panel)
        .title(label)
        .default_size(size(px(380.0), px(300.0)))
        .attributes(attributes)
        .on_open_change(move |event| {
            if event.open {
                return;
            }
            close_ui.windows.borrow_mut().remove(&close_id);
            close_ui
                .floating
                .update(|ids| ids.retain(|v| v != &close_id))
        })
        .content(move || {
            let u = content_ui.clone();
            let c = clip.clone();
            let mut preview = view().gap_2().min_w_0();
            if let Some(url) = &picture {
                preview = preview.child(
                    image(url.clone())
                        .test_id("floating-image")
                        .label(move || crate::l10n::tr("剪贴板图片"))
                        .w_full()
                        .h(px(196.0))
                        .object_fit(nsh_core::ResizeMode::Contain),
                );
            }
            if !clip.text.is_empty() {
                preview = preview.child(
                    super::safe_text_view()
                        .markdown(Some(SharedString::from(clip.text.clone())))
                        .selectable(true)
                        .text_color(move || theme().foreground),
                );
            } else if picture.is_none() {
                preview = preview.child(hint("此记录没有可预览的内容。"));
            }
            view()
                .flex_1()
                .min_h_0()
                .p_3()
                .gap_3()
                .bg(move || theme().card)
                .child(scroll().flex_1().min_h_0().child(preview))
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .items_center()
                        .child(action("复制已保存内容", true, move || {
                            u.copy_clip(c.clone())
                        }))
                        .child(quiet_action("关闭", || native::current_window().close())),
                )
        });
    if let Some(window) = native::open_window(card) {
        ui.windows.borrow_mut().insert(id.clone(), window);
        ui.floating.update(|ids| ids.push(id));
    } else {
        ui.notice.set("当前平台未允许创建悬浮窗口。".into());
    }
}

#[cfg(test)]
mod quick_paste_tests {
    use super::*;

    #[test]
    fn deleted_selection_does_not_silently_paste_another_record() {
        let clips = [Clip::text("test", "first"), Clip::text("test", "second")];
        assert_eq!(paste_target(&clips, "", None), Some(&clips[0]));
        assert_eq!(paste_target(&clips, &clips[1].id, None), Some(&clips[1]));
        assert_eq!(paste_target(&clips, "deleted", None), None);
        assert_eq!(paste_target(&clips, "", Some(9)), None);
        assert_eq!(paste_target(&[], "", None), None);
    }

    #[test]
    fn cursor_placement_uses_the_pointer_display_and_its_work_area() {
        use nsh_core::{desktop::DisplayId, geometry::point};

        let primary = Bounds::new(point(px(0.0), px(0.0)), size(px(1920.0), px(1080.0)));
        let secondary = Bounds::new(point(px(-1600.0), px(0.0)), size(px(1600.0), px(1000.0)));
        let work = Bounds::new(point(px(-1600.0), px(24.0)), size(px(1600.0), px(936.0)));
        let displays = [
            Display::new(DisplayId(1), primary, primary, true),
            Display::new(DisplayId(2), secondary, work, false),
        ];
        let frame = panel_frame(
            &displays,
            2,
            "cursor",
            None,
            Some(point(px(-80.0), px(950.0))),
        )
        .expect("secondary display");
        assert_eq!((frame.x, frame.y), (Some(px(-928.0)), Some(px(262.0))));
        let frame = panel_frame(
            &displays,
            2,
            "cursor",
            None,
            Some(point(px(-1540.0), px(4.0))),
        )
        .expect("secondary display near top");
        assert_eq!((frame.x, frame.y), (Some(px(-1532.0)), Some(px(24.0))));
        let centered = panel_frame(&displays, 2, "cursor", None, None).expect("primary display");
        assert_eq!((centered.x, centered.y), (Some(px(540.0)), Some(px(200.0))));
    }
}
