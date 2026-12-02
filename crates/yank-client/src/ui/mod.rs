//! Responsive, content-first native clipboard workspace.
mod controls;
mod desktop;
use crate::l10n::text;
use crate::{
    clipboard::WriteFormat,
    network::{Association, Decision},
    worker::{CaptureSource, Command, Snapshot, Worker},
};
use controls::{
    action, field, hint, icon, icon_action, keycap, nav_action, quiet_action, surface, title,
    toggle,
};
use nsh_base::{alert_dialog, theme};
use nsh_core::{platform::Appearance, prelude::*};
use std::{collections::HashMap, rc::Rc, sync::atomic::Ordering, time::Duration};
use yank_core::{Clip, ClipFormat, Preferences};

#[derive(Clone, Debug, PartialEq)]
struct Draft {
    text: String,
    collection: String,
}
impl From<&Clip> for Draft {
    fn from(clip: &Clip) -> Self {
        Self {
            text: clip.text.clone(),
            collection: clip.collection.clone(),
        }
    }
}

// Unknown/native formats may carry binary data even when the clip has a text fallback.
fn text_editable(clip: &Clip) -> bool {
    !matches!(clip.kind.as_str(), "image" | "files")
        && clip.formats.iter().all(|f| {
            f.mime
                .as_deref()
                .is_some_and(|mime| mime.starts_with("text/"))
        })
}

fn reduce_permissions(shared: &mut Preferences, proposed: &Preferences) {
    if !proposed.upload {
        shared.upload = false;
    }
    if proposed.token.is_empty() {
        shared.detach_account();
    }
    if !proposed.apply_remote {
        shared.apply_remote = false;
    }
}

#[derive(Clone)]
struct Ui {
    worker: Rc<Worker>,
    busy: Signal<String>,
    snapshot: Signal<Option<Snapshot>>,
    page: Signal<String>,
    query: Signal<String>,
    search_field: ElementRef,
    history_list: ElementRef,
    focus_row: Signal<Option<String>>,
    restore_history: Signal<Option<String>>,
    filter: Signal<String>,
    selected: Signal<String>,
    preview_from_detail: Signal<bool>,
    prefs: Signal<Preferences>,
    drafts: Signal<HashMap<String, Draft>>,
    preference_drafts: Signal<HashMap<&'static str, String>>,
    preference_fields: Rc<std::cell::RefCell<HashMap<&'static str, PreferenceBinding>>>,
    settings_query: Signal<String>,
    recording_hotkey: Signal<Option<&'static str>>,
    cleanup_draft: Signal<CleanupDraft>,
    cleanup_edited: Signal<bool>,
    pending_float: Signal<Option<String>>,
    tray_anchor: Signal<Option<Bounds<Points>>>,
    picking: Signal<bool>,
    collecting: Signal<bool>,
    recovery_pending: Signal<bool>,
    recovery_path: Signal<Option<std::path::PathBuf>>,
    queue: Signal<Vec<Clip>>,
    floating: Signal<Vec<String>>,
    windows: Rc<
        std::cell::RefCell<
            std::collections::HashMap<String, nsh_core::element::desktop::WindowRef>,
        >,
    >,
    smart_name: Signal<String>,
    smart_days: Signal<u32>,
    notice: Signal<String>,
    notice_revision: Signal<u64>,
    alert: Signal<String>,
    notice_opacity: Signal<f32>,
    copied: Signal<String>,
    minute: Signal<i64>,
    server: Signal<String>,
    username: Signal<String>,
    password: Signal<String>,
    code: Signal<String>,
    limit: Signal<u32>,
    prompting: Signal<bool>,
    close_prompting: Signal<bool>,
    close_after_save: Signal<Option<yank_core::CloseBehavior>>,
    editing: Signal<bool>,
    detail_more: Signal<bool>,
    dismissed_status: Signal<String>,
    queue_undo: Signal<Option<Clip>>,
    checked_clips: Signal<std::collections::HashSet<String>>,
}
impl Ui {
    fn new(worker: Rc<Worker>) -> Self {
        let initial = worker
            .shared
            .prefs
            .lock()
            .map(|p| p.clone())
            .unwrap_or_default();
        crate::l10n::init(initial.language.clone());
        Self {
            worker,
            busy: signal(String::new()),
            snapshot: signal(None),
            page: signal("history".into()),
            query: signal(String::new()),
            search_field: element_ref(),
            history_list: element_ref(),
            focus_row: signal(None),
            restore_history: signal(None),
            filter: signal("all".into()),
            selected: signal(String::new()),
            preview_from_detail: signal(false),
            cleanup_draft: signal(CleanupDraft::from_prefs(&initial)),
            cleanup_edited: signal(false),
            prefs: signal(initial),
            drafts: signal(HashMap::new()),
            preference_drafts: signal(HashMap::new()),
            preference_fields: Rc::default(),
            settings_query: signal(String::new()),
            recording_hotkey: signal(None),
            pending_float: signal(None),
            tray_anchor: signal(None),
            picking: signal(false),
            collecting: signal(false),
            recovery_pending: signal(false),
            recovery_path: signal(None),
            queue: signal(Vec::new()),
            floating: signal(Vec::new()),
            windows: Rc::default(),
            smart_name: signal(String::new()),
            smart_days: signal(0),
            notice: signal(String::new()),
            notice_revision: signal(0),
            alert: signal(String::new()),
            notice_opacity: signal(1.0),
            copied: signal(String::new()),
            minute: signal(yank_core::now_ts() / 60),
            server: signal(String::new()),
            username: signal(String::new()),
            password: signal(String::new()),
            code: signal(String::new()),
            limit: signal(100),
            prompting: signal(false),
            close_prompting: signal(false),
            close_after_save: signal(None),
            editing: signal(false),
            detail_more: signal(false),
            dismissed_status: signal(String::new()),
            queue_undo: signal(None),
            checked_clips: signal(std::collections::HashSet::new()),
        }
    }

    fn send(&self, mut command: Command) {
        if matches!(&command, Command::Logout) {
            let mut p = self.prefs.get();
            p.detach_account();
            self.revoke(&p, true);
            self.prefs.set(p);
        }
        let task = match &command {
            Command::Login(..) => Some("正在登录…"),
            Command::Export(..) => Some("正在导出…"),
            Command::Import(..) => Some("正在导入…"),
            Command::SendDitto(..) => Some("正在发送到 Ditto…"),
            _ => None,
        };
        if let Some(task) = task
            && let Ok(mut busy) = self.worker.shared.busy.lock()
        {
            if busy.is_some() {
                self.notice.set("请等待当前任务完成".into());
                return;
            }
            *busy = Some(task.into());
            self.busy.set(task.into());
        }

        if matches!(&command, Command::Login(..) | Command::Save(..)) {
            if let Ok(_permissions) = self.worker.shared.prefs.lock() {
                match &mut command {
                    Command::Login(_, _, _, revision) => {
                        *revision = self
                            .worker
                            .shared
                            .auth_revision
                            .fetch_add(1, Ordering::SeqCst)
                            + 1
                    }
                    Command::Save(_, revision) => {
                        *revision = self.worker.shared.auth_revision.load(Ordering::SeqCst)
                    }
                    _ => {}
                }
            } else {
                if task.is_some() {
                    self.busy.set(String::new());
                    if let Ok(mut busy) = self.worker.shared.busy.lock() {
                        *busy = None;
                    }
                }
                self.alert.set("设置不可用，请重启应用".into());
                return;
            }
        }
        if let Command::PairCode(_, _, epoch) = &mut command {
            *epoch = self.worker.shared.pair_epoch.load(Ordering::SeqCst);
        }
        if let Command::Unpair(id) = &command {
            self.worker.shared.revoke_peer(id);
        }
        if self.worker.commands.send(command).is_err() {
            self.busy.set(String::new());
            if let Ok(mut busy) = self.worker.shared.busy.lock() {
                *busy = None;
            }
            self.alert.set("后台服务已停止，请重启应用".into());
        }
    }
    fn selected(&self) -> Option<Clip> {
        let id = self.selected.get();
        self.snapshot.with(|s| {
            s.as_ref()
                .and_then(|s| s.selected.as_ref().filter(|c| c.id == id).cloned())
        })
    }
    fn with_history<T>(&self, read: impl FnOnce(Option<&Snapshot>) -> T) -> T {
        self.snapshot.with(|snapshot| {
            read(
                snapshot
                    .as_ref()
                    .filter(|s| s.query == self.query.get() && s.filter == self.filter.get()),
            )
        })
    }
    fn search(&self, query: String, filter: String) {
        self.checked_clips.set(Default::default());
        self.focus_row.set(None);
        self.selected.set(String::new());
        self.pending_float.set(None);
        self.query.set(query.clone());
        self.filter.set(filter.clone());
        self.limit.set(100);
        self.send(Command::Search(query, filter, 100));
    }

    fn open_saved_search(&self, view: yank_core::SavedView) {
        self.page.set("history".into());
        self.search(view.query, format!("smart:{}", view.id));
    }

    fn choose(&self, clip: Clip) {
        self.inspect(clip.id);
        if window().width.0 < 850.0 || !is_desktop() {
            self.page.set("detail".into());
        }
    }
    fn inspect(&self, id: String) {
        if self.selected.get() == id {
            return;
        }
        self.editing
            .set(self.drafts.with(|drafts| drafts.contains_key(&id)));
        self.detail_more.set(false);
        self.pending_float.set(None);
        self.selected.set(id.clone());
        self.send(Command::Select(id));
    }
    fn open_preview(&self) {
        self.preview_from_detail.set(self.page.get() == "detail");
        self.page.set("preview".into());
    }
    fn copy(&self) {
        if let Some(clip) = self.selected() {
            self.copy_clip(clip);
        }
    }
    fn copy_clip(&self, clip: Clip) {
        if is_desktop() {
            self.send(Command::Copy(clip, WriteFormat::Original));
        } else if !clip.text.is_empty() {
            set_clipboard(clip.text);
            self.notice.set("已复制，可以接着使用了".into());
        } else {
            self.notice.set("此平台不支持写入这种剪贴板格式".into());
        }
    }
    fn revoke(&self, prefs: &Preferences, logout: bool) {
        if let Ok(mut shared) = self.worker.shared.prefs.lock() {
            let pending_login = prefs.token.is_empty()
                && self
                    .worker
                    .shared
                    .busy
                    .lock()
                    .is_ok_and(|busy| busy.as_deref() == Some("正在登录…"));
            if logout
                || (shared.upload && !prefs.upload)
                || shared.token != prefs.token
                || shared.server_url != prefs.server_url
                || (shared.apply_remote && !prefs.apply_remote)
                || pending_login
            {
                self.worker
                    .shared
                    .auth_revision
                    .fetch_add(1, Ordering::SeqCst);
            }
            reduce_permissions(&mut shared, prefs);
        }
    }
    fn save(&self, prefs: Preferences) {
        self.revoke(&prefs, false);
        let mut displayed = prefs.clone();
        // Enabling uploads becomes visible only after the worker validates and persists it.
        displayed.upload &= self.worker.shared.prefs.lock().is_ok_and(|p| p.upload);
        crate::l10n::set(displayed.language.clone());
        self.prefs.set(displayed);
        self.send(Command::Save(prefs, 0));
    }
    fn draft(&self) -> Option<Draft> {
        let clip = self.selected()?;
        Some(
            self.drafts
                .with(|drafts| drafts.get(&clip.id).cloned())
                .unwrap_or_else(|| Draft::from(&clip)),
        )
    }
    fn edit_draft(&self, edit: impl FnOnce(&mut Draft)) {
        if let Some(clip) = self.selected() {
            self.drafts.update(|drafts| {
                edit(
                    drafts
                        .entry(clip.id.clone())
                        .or_insert_with(|| Draft::from(&clip)),
                )
            });
        }
    }
    fn dirty(&self) -> bool {
        self.selected()
            .zip(self.draft())
            .is_some_and(|(clip, draft)| draft != Draft::from(&clip))
    }
    fn pending(&self) -> bool {
        !self.busy.get().is_empty() || self.picking.get()
    }
    fn feedback(&self) -> String {
        if self.pending() {
            return if self.picking.get() {
                crate::l10n::tr("请选择文件…")
            } else {
                crate::l10n::render(&self.busy.get())
            };
        }
        let error = self
            .snapshot
            .with(|s| s.as_ref().map(|s| s.error.clone()).unwrap_or_default());
        if !error.is_empty() {
            crate::l10n::message("操作失败：{error}", &[("error", (error).to_string())])
        } else {
            crate::l10n::render(&self.notice.get())
        }
    }
    fn back(&self) -> bool {
        if keyboard_height().0 > 0.0 {
            dismiss_keyboard();
            return true;
        }
        let current = self.page.get();
        let next = match current.as_str() {
            "preview" if self.preview_from_detail.get() => "detail",
            "history" => return false,
            _ => "history",
        };
        if next == "history" && matches!(current.as_str(), "detail" | "preview") {
            let id = self.selected.get();
            self.restore_history.set((!id.is_empty()).then_some(id));
        }
        self.page.set(next.into());
        true
    }
    fn open_float(&self) {
        if let Some(clip) = self.selected() {
            desktop::floating(self.clone(), clip);
        } else if let Some(id) = if self.selected.get().is_empty() {
            self.snapshot.with(|s| {
                s.as_ref()
                    .and_then(|s| s.clips.first().map(|c| c.id.clone()))
            })
        } else {
            Some(self.selected.get())
        } {
            self.selected.set(id.clone());
            self.pending_float.set(Some(id.clone()));
            self.send(Command::Select(id));
        }
    }
}

pub fn app() -> impl IntoElement {
    if let Ok(tokens) = nsh_base::tokens_of(Some(include_str!("theme.json"))) {
        set_tokens(tokens);
    }
    let native_dir = data_dir();
    let real = native_dir.is_some();
    let directory = std::env::var_os("YANK_DATA_DIR")
        .map(std::path::PathBuf::from)
        .or(native_dir)
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!("yank-headless-{}", yank_core::new_id()))
        });
    let worker = match Worker::start(directory, real) {
        Ok(worker) => Rc::new(worker),
        Err(error) => {
            return view()
                .p_6()
                .child(text(crate::l10n::message(
                    "无法打开本地资料库：{error}",
                    &[("error", (error).to_string())],
                )))
                .into_element();
        }
    };
    let ui = Ui::new(worker);
    let notices = ui.clone();
    effect(move || {
        let notice = notices.notice.get();
        let revision = notices.notice_revision.get();
        if !notice.is_empty() {
            notices.notice_opacity.set(1.0);
            let ui = notices.clone();
            let fade = notices.clone();
            let fading = notice.clone();
            set_timeout(Duration::from_millis(3800), move || {
                if fade.notice.get_untracked() == fading
                    && fade.notice_revision.get_untracked() == revision
                {
                    fade.notice_opacity.set(0.0);
                }
            });
            set_timeout(Duration::from_secs(4), move || {
                if ui.notice.get_untracked() == notice
                    && ui.notice_revision.get_untracked() == revision
                {
                    ui.notice.set(String::new());
                }
            });
        }
    });
    let appearance = ui.clone();
    effect(move || {
        set_color_scheme(match appearance.prefs.get().theme.as_str() {
            "dark" => Appearance::Dark,
            "light" => Appearance::Light,
            _ => Appearance::System,
        })
    });
    desktop::install(ui.clone());
    let back = ui.clone();
    on_back_press(move || back.back());
    let state = ui.clone();
    cleanup(move || state.worker.shared.stop.store(true, Ordering::Relaxed));
    let state = ui.clone();
    let startup_done = std::cell::Cell::new(false);
    set_interval(Duration::from_millis(80), move || {
        state.minute.set(yank_core::now_ts() / 60);
        state
            .recovery_pending
            .set(state.worker.shared.recovery_pending.load(Ordering::Relaxed));
        let captured = state
            .worker
            .shared
            .collected
            .lock()
            .map(|mut clips| std::mem::take(&mut *clips))
            .unwrap_or_default();
        if !captured.is_empty() {
            state.queue.update(|queue| {
                for clip in captured {
                    if queue.len() >= 1000 {
                        break;
                    }
                    if !queue.iter().any(|c| c.id == clip.id) {
                        queue.push(clip);
                    }
                }
            });
        }
        state.busy.set(
            state
                .worker
                .shared
                .busy
                .lock()
                .ok()
                .and_then(|s| s.clone())
                .unwrap_or_default(),
        );
        while let Ok(snapshot) = state.worker.snapshots.try_recv() {
            if let Some(feedback) = &snapshot.feedback
                && state.snapshot.with(|previous| {
                    previous
                        .as_ref()
                        .and_then(|previous| previous.feedback.as_ref())
                        .is_none_or(|previous| previous.sequence != feedback.sequence)
                })
            {
                state.notice.set(feedback.message.clone());
                state.notice_revision.set(feedback.sequence);
                state
                    .copied
                    .set(feedback.copied_id.clone().unwrap_or_default());
                let ui = state.clone();
                let sequence = feedback.sequence;
                set_timeout(Duration::from_millis(600), move || {
                    if ui.snapshot.with(|snapshot| {
                        snapshot
                            .as_ref()
                            .and_then(|snapshot| snapshot.feedback.as_ref())
                            .is_some_and(|feedback| feedback.sequence == sequence)
                    }) {
                        ui.copied.set(String::new());
                    }
                });
            }
            if !startup_done.replace(true)
                && is_desktop()
                && (snapshot.prefs.silent_start
                    || std::env::args().any(|arg| arg == "--background"))
            {
                nsh_core::element::desktop::main_window().hide();
            }
            if state.snapshot.with(Option::is_none) {
                state.server.set(snapshot.prefs.server_url.clone());
                state.username.set(snapshot.prefs.username.clone());
            }
            if state.prefs.get().token != snapshot.prefs.token && !snapshot.prefs.token.is_empty() {
                state.password.set(String::new());
            }
            crate::l10n::set(snapshot.prefs.language.clone());
            state.prefs.set(snapshot.prefs.clone());
            if snapshot.query == state.query.get() && snapshot.filter == state.filter.get() {
                if let Some(clip) = &snapshot.selected {
                    state.drafts.update(|drafts| {
                        if drafts
                            .get(&clip.id)
                            .is_some_and(|draft| *draft == Draft::from(clip))
                        {
                            drafts.remove(&clip.id);
                        }
                    });
                }
                state.snapshot.set(Some(snapshot));
                if let Some(id) = state.pending_float.get()
                    && let Some(clip) = state.selected().filter(|clip| clip.id == id)
                {
                    state.pending_float.set(None);
                    desktop::floating(state.clone(), clip);
                }
            }
        }
        if state.recovery_pending.get() && !state.prompting.get() && !state.pending() {
            let path = state
                .worker
                .shared
                .recovery_backup
                .lock()
                .ok()
                .and_then(|mut path| path.take());
            if let Some(path) = path {
                state.recovery_path.set(Some(path.clone()));
                state.prompting.set(true);
                let ui = state.clone();
                let answer = alert_dialog().title(crate::l10n::tr("本地历史文件不存在，恢复自动备份？"))
                    .description(crate::l10n::tr("仅恢复剪贴板历史，不包含账号或登录凭据。恢复失败后可以在设置中重试；等待恢复期间暂停自动采集和自动备份，保护原备份。"))
                    .cancel("empty", crate::l10n::tr("暂不恢复，使用空资料库")).action("restore", crate::l10n::tr("恢复历史")).show();
                spawn(async move {
                    if answer
                        .await
                        .is_ok_and(|a| a.action.as_deref() == Some("restore"))
                    {
                        ui.send(Command::Import(path));
                    } else {
                        ui.worker
                            .shared
                            .recovery_pending
                            .store(false, Ordering::Relaxed);
                        ui.recovery_pending.set(false);
                    }
                    ui.prompting.set(false);
                });
            }
        }
        if !state.prompting.get() {
            let pending = state
                .worker
                .shared
                .prompts
                .lock()
                .ok()
                .and_then(|p| p.first().map(|p| (p.peer.clone(), p.account.clone())));
            if let Some((peer, invitation)) = pending {
                state.prompting.set(true);
                let ui = state.clone();
                let mut dialog = alert_dialog()
                    .title(crate::l10n::render(&crate::l10n::message(
                        "与 {0} 配对？",
                        &[("0", (peer.name).to_string())],
                    )))
                    .description(crate::l10n::render(&crate::l10n::message(
                        "设备码 {0}。确认后，这台设备可以收发你的剪贴板记录。",
                        &[("0", (peer.code).to_string())],
                    )))
                    .cancel("reject", crate::l10n::tr("拒绝"))
                    .action("pair", crate::l10n::tr("仅设备互通"));
                if invitation.is_some() {
                    dialog = dialog.action("account", crate::l10n::tr("配对并选择登录关联账号"));
                } else if !state.prefs.get().token.is_empty() {
                    dialog = dialog.action("account", crate::l10n::tr("互通并邀请关联账号"));
                }
                let answer = dialog.show();
                spawn(async move {
                    let choice = answer.await.ok().and_then(|a| a.action);
                    let prefs = ui.prefs.get();
                    let account = if choice.as_deref() == Some("account") {
                        if let Some(invitation) = invitation {
                            if let Ok(mut value) = ui.worker.shared.association.lock() {
                                *value = Some(invitation);
                            }
                            None
                        } else {
                            Some(Association {
                                server_url: prefs.server_url,
                                username: prefs.username,
                            })
                        }
                    } else {
                        None
                    };
                    ui.worker.shared.decide(
                        &peer.id,
                        Decision {
                            accept: matches!(choice.as_deref(), Some("pair" | "account")),
                            account,
                        },
                    );
                    ui.prompting.set(false);
                });
            }
        }
        let association = state
            .worker
            .shared
            .association
            .lock()
            .ok()
            .and_then(|mut a| a.take());
        if let Some(a) = association {
            state.server.set(a.server_url);
            state.username.set(a.username);
            state.page.set("settings".into());
            state
                .notice
                .set("对方邀请你关联账号；可以登录，也可以保持仅设备互通。".into());
        }
    });
    let state = ui.clone();
    on_key("mod+f", move |_| {
        state.page.set("history".into());
        state.search_field.focus();
    });
    let state = ui.clone();
    on_key_with(
        "escape",
        KeyOptions {
            when: nsh_core::keymap::When::Always,
            ..Default::default()
        },
        move |_| {
            if !state.back() && is_desktop() {
                nsh_core::element::desktop::main_window().hide();
            }
        },
    );
    let state = ui.clone();
    on_key("ctrl+enter", move |_| {
        if matches!(state.page.get().as_str(), "history" | "detail" | "preview")
            && let Some(clip) = state.selected().filter(|clip| !clip.text.is_empty())
        {
            if is_desktop() {
                state.send(Command::Copy(clip, WriteFormat::PlainText));
            } else {
                set_clipboard(clip.text);
            }
        }
    });
    let desktop = computed(|| window().width.0 >= 850.0 && is_desktop());
    let top = ui.clone();
    let side = ui.clone();
    let content = ui.clone();
    let foot = ui.clone();
    view()
        .flex_1()
        .p_safe_area()
        .pb(move || px(safe_area().bottom.0.max(keyboard_height().0)))
        .bg(move || theme().background)
        .text_color(move || theme().foreground)
        .child(when(move || is_desktop() && !desktop.get(), {
            let ui = ui.clone();
            move || desktop::title_bar(ui.clone())
        }))
        .child(
            view()
                .flex_row()
                .flex_1()
                .min_h_0()
                .child(when(move || desktop.get(), move || sidebar(side.clone())))
                .child(
                    view()
                        .flex_1()
                        .min_w_0()
                        .child(header(top))
                        .child(when(move || !desktop.get(), {
                            let ui = ui.clone();
                            move || mobile_nav(ui.clone())
                        }))
                        .child(dynamic(move || match content.page.get().as_str() {
                            "devices" => devices(content.clone()).into_element(),
                            "settings" => settings(content.clone()).into_element(),
                            "detail" => details(content.clone()).into_element(),
                            "queue" => queue(content.clone()).into_element(),
                            "preview" => preview(content.clone()).into_element(),
                            "smart" => smart_editor(content.clone()).into_element(),
                            "lists" => lists(content.clone()).into_element(),
                            _ => history(content.clone(), desktop).into_element(),
                        })),
                ),
        )
        .child(feedback(foot))
        .into_element()
}
fn platform_shortcut(value: &str) -> String {
    value
        .split('+')
        .map(|part| {
            if part.len() == 1 || part.starts_with('f') && part[1..].parse::<u8>().is_ok() {
                part.to_uppercase()
            } else {
                part.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("+")
        .replace("mod+", if apple_keys() { "⌘" } else { "Ctrl+" })
        .replace("shift+", if apple_keys() { "⇧" } else { "Shift+" })
        .replace("alt+", if apple_keys() { "⌥" } else { "Alt+" })
        .replace("ctrl+", "Ctrl+")
}

fn feedback(ui: Ui) -> impl IntoElement {
    let warning = computed({
        let ui = ui.clone();
        move || {
            let alert = ui.alert.get();
            ui.snapshot.with(|snapshot| {
                let Some(snapshot) = snapshot else {
                    return alert;
                };
                if !snapshot.error.is_empty() {
                    return crate::l10n::message(
                        "操作失败：{error}",
                        &[("error", snapshot.error.clone())],
                    );
                }
                if !alert.is_empty() {
                    return alert;
                }
                if ["失败", "不可用", "权限", "快捷键"]
                    .iter()
                    .any(|part| snapshot.network_status.contains(part))
                {
                    snapshot.network_status.clone()
                } else {
                    String::new()
                }
            })
        }
    });
    let dismissed = ui.clone();
    let dismiss = ui.clone();
    let settings = ui.clone();
    let notice = ui.clone();
    let status = ui.clone();
    view()
        .relative()
        .gap_1()
        .child(when(
            move || !warning.get().is_empty() && dismissed.dismissed_status.get() != warning.get(),
            move || {
                let dismiss = dismiss.clone();
                let settings = settings.clone();
                view()
                    .px_4()
                    .py_2()
                    .gap_2()
                    .flex_row()
                    .items_center()
                    .bg(move || theme().accent)
                    .child(text("⚠").text_color(move || {
                        theme().color("warning").unwrap_or(theme().destructive)
                    }))
                    .child(
                        text(move || platform_shortcut(&crate::l10n::render(&warning.get())))
                            .text_xs()
                            .number_of_lines(2u32)
                            .flex_1(),
                    )
                    .child(quiet_action("去设置", move || {
                        settings.page.set("settings".into())
                    }))
                    .child(quiet_action("关闭提示", move || {
                        dismiss.dismissed_status.set(warning.get())
                    }))
            },
        ))
        .child(when(
            {
                let ui = ui.clone();
                move || !ui.notice.get().is_empty()
            },
            move || {
                let ui = notice.clone();
                let opacity = notice.clone();
                surface()
                    .absolute()
                    .pointer_events(nsh_core::PointerEvents::None)
                    .right(px(16.0))
                    .bottom(percentage(1.0))
                    .mb_2()
                    .max_w(move || px((window().width.0 - 32.0).min(420.0)))
                    .shadow_md()
                    .py_2()
                    .opacity(move || opacity.notice_opacity.get())
                    .transition_opacity()
                    .duration(move || if reduce_motion() { 0.0_f32 } else { 180.0_f32 })
                    .child(hint(move || ui.notice.get()))
            },
        ))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .px_4()
                .py_1()
                .border_t_1()
                .border_color(move || theme().border)
                .child(
                    text("●")
                        .text_xs()
                        .text_color(move || theme().color("success").unwrap_or(theme().primary)),
                )
                .child(hint("本地资料库可用"))
                .child(view().flex_1())
                .child(hint(move || {
                    crate::l10n::tr(match status.prefs.get().mode.as_str() {
                        "direct" => "仅直连",
                        "auto" => "自动 NAT / 中继保底",
                        _ => "默认中继",
                    })
                })),
        )
}
fn navigate(ui: &Ui, delta: isize, focus_row: bool) {
    let selected = ui.selected.get();
    let target = ui.with_history(|snapshot| {
        let clips = &snapshot?.clips;
        let last = clips.len().checked_sub(1)?;
        let index = clips
            .iter()
            .position(|clip| clip.id == selected)
            .map_or(0, |at| at.saturating_add_signed(delta).min(last));
        Some((index, clips[index].id.clone()))
    });
    if let Some((index, id)) = target {
        if id == selected {
            return;
        }
        ui.inspect(id.clone());
        if focus_row {
            ui.focus_row.set(Some(id));
        }
        ui.history_list
            .scroll_to_index(index as u32, percentage(0.5), px(0.0), false);
    }
}
fn sidebar(ui: Ui) -> impl IntoElement {
    let u = ui.clone();
    let s = ui.clone();
    let d = ui.clone();
    let q = ui.clone();
    let settings = ui.clone();
    let mut nav = view()
        .p_4()
        .gap_2()
        .child(desktop::brand(ui.clone()))
        .child(view().h(px(12.0)))
        .child(nav_action(
            "全部记录",
            "clipboard",
            {
                let ui = ui.clone();
                move || {
                    ui.page.get() == "history"
                        && matches!(
                            ui.filter.get().as_str(),
                            "all" | "text" | "link" | "image" | "code" | "color" | "files"
                        )
                }
            },
            move || {
                u.page.set("history".into());
                u.search(u.query.get(), "all".into());
            },
        ))
        .child(nav_action(
            "收藏",
            "star",
            {
                let ui = ui.clone();
                move || ui.page.get() == "history" && ui.filter.get() == "pinned"
            },
            move || {
                s.page.set("history".into());
                s.search(s.query.get(), "pinned".into());
            },
        ))
        .child(nav_action(
            "设备与同步",
            "monitor",
            {
                let ui = ui.clone();
                move || ui.page.get() == "devices"
            },
            move || d.page.set("devices".into()),
        ))
        .child(nav_action(
            "顺序复制",
            "list-ordered",
            {
                let ui = ui.clone();
                move || ui.page.get() == "queue"
            },
            move || q.page.set("queue".into()),
        ))
        .child(view().h(px(12.0)));
    let views = ui.clone();
    let boards = ui.clone();
    let select = ui.clone();
    let boardselect = ui.clone();
    nav = nav
        .child(hint("智能列表"))
        .child(each(
            move || {
                views
                    .snapshot
                    .with(|s| s.as_ref().map(|s| s.views.clone()).unwrap_or_default())
            },
            |v: &yank_core::SavedView| v.id.clone(),
            move |item: ReadSignal<yank_core::SavedView>, _| {
                let ui = select.clone();
                let active = ui.clone();
                nav_action(
                    move || saved_view_label(&item.get()),
                    yank_core::icons::kind(&item.get_untracked().filter),
                    move || {
                        active.page.get() == "history"
                            && active.filter.get() == format!("smart:{}", item.get().id)
                    },
                    move || ui.open_saved_search(item.get()),
                )
            },
        ))
        .child(hint("收藏板"))
        .child(each(
            move || {
                boards
                    .snapshot
                    .with(|s| s.as_ref().map(|s| s.boards.clone()).unwrap_or_default())
            },
            |v: &String| v.clone(),
            move |board: ReadSignal<String>, _| {
                let ui = boardselect.clone();
                let active = ui.clone();
                nav_action(
                    move || board.get(),
                    "folder",
                    move || active.page.get() == "history" && active.filter.get() == board.get(),
                    move || {
                        ui.page.set("history".into());
                        ui.search(ui.query.get(), board.get());
                    },
                )
            },
        ));
    let stats = ui.clone();
    view()
        .w(px(220.0))
        .flex_shrink_0()
        .min_h_0()
        .bg(move || theme().secondary)
        .border_r_1()
        .border_color(move || theme().border)
        .child(scroll().flex_1().min_h_0().child(nav))
        .child(
            view()
                .p_4()
                .gap_2()
                .child(hint(move || {
                    stats.snapshot.with(|s| {
                        s.as_ref()
                            .map(|s| {
                                crate::l10n::message(
                                    "{0} 条记录 · {1} 条收藏",
                                    &[
                                        ("0", (s.stats.clips).to_string()),
                                        ("1", (s.stats.pinned).to_string()),
                                    ],
                                )
                            })
                            .unwrap_or_else(|| crate::l10n::tr("正在打开本地资料库…"))
                    })
                }))
                .child(nav_action(
                    "设置与账号",
                    "settings",
                    {
                        let ui = ui.clone();
                        move || ui.page.get() == "settings"
                    },
                    move || settings.page.set("settings".into()),
                )),
        )
}
fn mobile_nav(ui: Ui) -> impl IntoElement {
    let mut row = view()
        .flex_row()
        .gap_1()
        .px_2()
        .py_1()
        .bg(move || theme().secondary);
    for (label, page, symbol) in [
        ("记录", "history", "clipboard"),
        ("设备", "devices", "monitor"),
        ("列表", "lists", "folder"),
        ("队列", "queue", "list-ordered"),
        ("设置", "settings", "settings"),
    ] {
        let u = ui.clone();
        let selected = ui.clone();
        let active = computed(move || match selected.page.get().as_str() {
            "detail" | "preview" => page == "history",
            "smart" => page == "lists",
            current => current == page,
        });
        row = row.child(
            nsh_base::button()
                .on_press(move || u.page.set(page.into()))
                .min_w_0()
                .flex_1()
                .min_h(px(48.0))
                .gap_1()
                .items_center()
                .justify_center()
                .rounded(move || theme().radius)
                .bg(move || {
                    if active.get() {
                        theme().accent
                    } else {
                        theme().secondary
                    }
                })
                .border_b(px(2.0))
                .border_color(move || {
                    if active.get() {
                        theme().primary
                    } else {
                        theme().secondary
                    }
                })
                .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring))
                .selected(move || active.get())
                .child(icon(symbol))
                .child(text(crate::l10n::label(label)).text_xs().truncate()),
        );
    }
    row
}
fn page_title(ui: &Ui) -> String {
    let page = ui.page.get();
    if page == "history" {
        let filter = ui.filter.get();
        if let Some(id) = filter.strip_prefix("smart:")
            && let Some(label) = ui.snapshot.with(|snapshot| {
                snapshot
                    .as_ref()?
                    .views
                    .iter()
                    .find(|view| view.id == id)
                    .map(saved_view_label)
            })
        {
            return label;
        }
        if ui.snapshot.with(|snapshot| {
            snapshot
                .as_ref()
                .is_some_and(|s| s.boards.contains(&filter))
        }) {
            return filter;
        }
        return crate::l10n::tr(if filter == "pinned" {
            "收藏"
        } else {
            "全部记录"
        });
    }
    crate::l10n::tr(match page.as_str() {
        "settings" => "设置与账号",
        "devices" => "设备与同步",
        "queue" => "顺序复制",
        "preview" => "内容预览",
        "detail" => "内容详情",
        _ => "智能列表",
    })
}

fn header(ui: Ui) -> impl IntoElement {
    let heading = ui.clone();
    let back = ui.clone();
    let capture = ui.clone();
    let capture_workspace = computed(move || matches!(ui.page.get().as_str(), "history" | "queue"));
    let status = ui.clone();
    let toggle_ui = ui.clone();
    let compact = computed(|| is_desktop() && window().width.0 < 520.0);
    let heading = view()
        .app_class(move || {
            Some(SharedString::from(if compact.get() {
                "flex flex-row items-center justify-between gap-2 min-w-0"
            } else {
                "flex flex-col flex-1 gap-1 min-w-0"
            }))
        })
        .child(
            text(move || page_title(&heading))
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .role(AccessibilityRole::Header)
                .accessibility_level(1)
                .truncate(),
        )
        .child(when(
            move || capture_workspace.get(),
            || {
                hint(if is_desktop() {
                    "本地优先 · 无需账号"
                } else {
                    "前台手动记录 · 无需账号"
                })
            },
        ));
    let actions = view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(when(
            move || is_desktop() && capture_workspace.get(),
            move || {
                let label = status.clone();
                let toggle_ui = toggle_ui.clone();
                action(
                    move || {
                        crate::l10n::tr(if label.prefs.get().capture {
                            "● 记录中"
                        } else {
                            "○ 已暂停"
                        })
                    },
                    false,
                    move || {
                        let mut prefs = toggle_ui.prefs.get();
                        prefs.capture = !prefs.capture;
                        toggle_ui.save(prefs);
                    },
                )
                .accessibility_label(move || {
                    Some(SharedString::from(crate::l10n::tr("切换记录状态")))
                })
            },
        ))
        .child(when(
            move || capture_workspace.get(),
            move || {
                let capture = capture.clone();
                icon_action("记录剪贴板", "clipboard", true, move || {
                    capture_now(capture.clone())
                })
            },
        ));
    view()
        .app_class(move || {
            Some(SharedString::from(if compact.get() {
                "flex flex-col gap-2"
            } else {
                "flex flex-row items-center gap-3"
            }))
        })
        .px_4()
        .py_3()
        .border_b_1()
        .border_color(move || theme().border)
        .child(when(move || back.page.get() == "detail", {
            let ui = ui.clone();
            move || {
                let ui = ui.clone();
                quiet_action("返回历史", move || {
                    ui.back();
                })
            }
        }))
        .child(heading)
        .child(actions)
}
fn capture_now(ui: Ui) {
    let source = if is_desktop() {
        CaptureSource::System
    } else {
        CaptureSource::Foreground
    };
    spawn(async move {
        let value = clipboard_string().await;
        let files = if is_desktop() {
            clipboard_files().await
        } else {
            Vec::new()
        };
        if !files.is_empty() {
            ui.send(Command::Capture(
                Clip::from_formats("", &files.join("\n"), vec![ClipFormat::file_list(&files)]),
                source,
            ));
        } else if !value.is_empty() {
            ui.send(Command::Capture(Clip::text("", &value), source));
        } else {
            ui.notice.set(
                if is_desktop() {
                    "剪贴板中没有可读取的文字或文件；桌面图片会自动记录。"
                } else {
                    "剪贴板中没有可读取的文字。移动端仅支持前台手动记录文字。"
                }
                .into(),
            );
        }
    });
}
fn history(ui: Ui, desktop: Memo<bool>) -> impl IntoElement {
    let restoring = ui.restore_history.get_untracked();
    if let Some(id) = restoring.clone() {
        let ui = ui.clone();
        // The history owns this callback so it survives the detail controls unmounting.
        request_animation_frame(move |_| {
            ui.restore_history.set(None);
            let index =
                ui.with_history(|snapshot| snapshot?.clips.iter().position(|clip| clip.id == id));
            if let Some(index) = index.filter(|_| ui.selected.get() == id) {
                ui.history_list
                    .scroll_to_index(index as u32, percentage(0.5), px(0.0), false);
                if is_desktop() {
                    ui.focus_row.set(Some(id));
                }
            } else if is_desktop() {
                ui.search_field.focus();
            }
        });
    }
    if is_desktop() {
        let search_focused = signal(false);
        ui.search_field
            .on_focus_in(move || search_focused.set(true));
        ui.search_field
            .on_focus_out(move || search_focused.set(false));
        let state = ui.clone();
        effect(move || {
            // Only the search input opts into navigation while editing. The
            // inline details editor keeps its arrow and number shortcuts.
            let when = if search_focused.get() {
                nsh_core::keymap::When::Always
            } else {
                nsh_core::keymap::When::NotEditing
            };
            if search_focused.get() {
                let state = state.clone();
                on_key_with(
                    "shift+enter",
                    KeyOptions {
                        when,
                        ..Default::default()
                    },
                    move |_| desktop::paste_selected(&state, None, WriteFormat::PlainText),
                );
            }
            for (key, delta) in [("arrowdown", 1), ("arrowup", -1)] {
                if !search_focused.get() {
                    continue;
                }
                let state = state.clone();
                on_key_with(
                    key,
                    KeyOptions {
                        when,
                        repeat: true,
                        ..Default::default()
                    },
                    move |_| navigate(&state, delta, false),
                );
            }
            for (index, digit) in ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"]
                .iter()
                .enumerate()
            {
                let state = state.clone();
                on_key_with(
                    &format!("mod+{digit}"),
                    KeyOptions {
                        when,
                        ..Default::default()
                    },
                    move |_| desktop::paste_selected(&state, Some(index), WriteFormat::Original),
                );
            }
        });
    }
    let query = ui.clone();
    let change = ui.clone();
    let rows = ui.clone();
    let keys = ui.clone();
    let row = ui.clone();
    let info = ui.clone();
    let more = ui.clone();
    let detail = ui.clone();
    view()
        .flex_1()
        .min_h_0()
        .p_4()
        .gap_3()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(icon("search"))
                .child(
                    view().flex_1().min_w_0().child(
                        field(
                            "搜索文字、标题或收藏板",
                            move || query.query.get(),
                            move |value| {
                                change.search(value.into(), change.filter.get());
                            },
                        )
                        .hide_label()
                        .element_ref(&ui.search_field)
                        .auto_focus(is_desktop() && restoring.is_none())
                        .on_submit({
                            let ui = ui.clone();
                            move |_| desktop::paste_selected(&ui, None, WriteFormat::Original)
                        }),
                    ),
                )
                .child(when(
                    {
                        let ui = ui.clone();
                        move || !ui.query.get().is_empty()
                    },
                    {
                        let ui = ui.clone();
                        move || {
                            let ui = ui.clone();
                            quiet_action("清除搜索", move || {
                                ui.search(String::new(), ui.filter.get());
                                ui.search_field.focus();
                            })
                        }
                    },
                )),
        )
        .child(history_filters(ui.clone()))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(history_selection(ui.clone()))
                .child(hint(move || {
                    info.with_history(|s| {
                        s.map(|s| {
                            crate::l10n::message(
                                "{0} 条结果",
                                &[("0", (s.clips.len()).to_string())],
                            )
                        })
                        .unwrap_or_else(|| crate::l10n::tr("正在读取本地历史…"))
                    })
                }))
                .child(view().flex_1())
                .child(when(
                    {
                        let ui = ui.clone();
                        move || !ui.query.get().trim().is_empty()
                    },
                    {
                        let ui = ui.clone();
                        move || {
                            let ui = ui.clone();
                            quiet_action("保存筛选为智能列表", move || {
                                let filter = ui.filter.get();
                                let days = ui.snapshot.with(|snapshot| {
                                    let id = filter.strip_prefix("smart:")?;
                                    snapshot
                                        .as_ref()?
                                        .views
                                        .iter()
                                        .find(|view| view.id == id)
                                        .map(|view| view.days)
                                });
                                ui.smart_days.set(days.unwrap_or(0));
                                ui.page.set("smart".into())
                            })
                        }
                    },
                )),
        )
        .child(
            view()
                .flex_row()
                .flex_1()
                .min_h_0()
                .gap_4()
                .child(
                    view()
                        .flex_1()
                        .min_w_0()
                        .child(
                            virtual_list(
                                move || rows.with_history(|s| s.map_or(0, |s| s.clips.len())),
                                move |at| clip_row(row.clone(), at),
                            )
                            .keys(move || {
                                keys.with_history(|s| {
                                    s.map(|s| {
                                        s.clips.iter().map(|c| c.id.clone()).collect::<Vec<_>>()
                                    })
                                    .unwrap_or_default()
                                })
                            })
                            .element_ref(&ui.history_list)
                            .estimated_item_size(px(70.0))
                            .flex_1()
                            .empty(empty_history(ui.clone())),
                        )
                        .child(when(
                            {
                                let ui = ui.clone();
                                move || {
                                    ui.with_history(|snapshot| {
                                        snapshot.is_some_and(|snapshot| {
                                            snapshot.has_more || snapshot.has_earlier
                                        })
                                    })
                                }
                            },
                            move || {
                                let more = more.clone();
                                action(
                                    {
                                        let ui = ui.clone();
                                        move || {
                                            crate::l10n::tr(
                                                if ui.snapshot.with(|snapshot| {
                                                    snapshot
                                                        .as_ref()
                                                        .is_some_and(|snapshot| snapshot.has_more)
                                                }) {
                                                    "加载更多记录"
                                                } else {
                                                    "加载更早的记录"
                                                },
                                            )
                                        }
                                    },
                                    false,
                                    move || {
                                        more.limit
                                            .update(|limit| *limit = limit.saturating_add(100));
                                        if more.snapshot.with(|snapshot| {
                                            snapshot
                                                .as_ref()
                                                .is_some_and(|snapshot| snapshot.has_more)
                                        }) {
                                            more.send(Command::Search(
                                                more.query.get(),
                                                more.filter.get(),
                                                more.limit.get(),
                                            ));
                                        } else {
                                            more.send(Command::Earlier);
                                        }
                                    },
                                )
                            },
                        )),
                )
                .child(when(
                    move || desktop.get(),
                    move || {
                        view()
                            .w(move || px((window().width.0 * 0.30).clamp(260.0, 360.0)))
                            .child(details(detail.clone()))
                    },
                )),
        )
}
fn empty_history(ui: Ui) -> impl IntoElement {
    let query = ui.query;
    let filter = ui.filter;
    let unfiltered = computed(move || query.get().is_empty() && filter.get() == "all");
    when(
        move || ui.with_history(|snapshot| snapshot.is_some()),
        move || {
            surface()
                .child(
                    text(move || {
                        crate::l10n::tr(if unfiltered.get() {
                            "复制过的内容，会留在这里"
                        } else {
                            "没有匹配的记录"
                        })
                    })
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD),
                )
                .child(hint(move || {
                    if unfiltered.get() {
                        "先复制一段文字，或点“记录剪贴板”。不登录也能使用。"
                    } else {
                        "试试其他关键词，或切回全部记录。"
                    }
                }))
        },
    )
}

fn history_filters(ui: Ui) -> impl IntoElement {
    let mut chips = nsh_base::radio_group().flex_row().flex_wrap().gap_1();
    for (label, filter) in [
        ("全部记录", "all"),
        ("文字", "text"),
        ("链接", "link"),
        ("图片", "image"),
        ("文件", "files"),
        ("代码", "code"),
        ("颜色", "color"),
    ] {
        let selected = ui.clone();
        let change = ui.clone();
        chips = chips.child(
            nsh_base::radio()
                .checked(move || selected.filter.get() == filter)
                .on_change(move |checked: &bool| {
                    if *checked {
                        change.search(change.query.get(), filter.into());
                    }
                })
                .min_h(move || px(if is_desktop() { 32.0 } else { 44.0 }))
                .px_2()
                .rounded(px(6.0))
                .bg(move || theme().background)
                .checked_style(|style| style.bg(theme().accent))
                .hover(|style| style.bg(theme().muted))
                .focus_visible(|style| style.outline(px(3.0)).outline_color(theme().ring))
                .child(text(crate::l10n::label(label)).text_sm()),
        );
    }
    chips
}
fn history_selection(ui: Ui) -> impl IntoElement {
    let all = ui.clone();
    let clear = ui.clone();
    let delete = ui.clone();
    let count = ui.clone();
    let loaded = ui.clone();
    view().flex_row().flex_wrap().gap_2().items_center()
        .child(when(move || loaded.with_history(|snapshot| snapshot.is_some_and(|s| !s.clips.is_empty())), move || {
            let all = all.clone();
            quiet_action("选择已加载记录", move || {
                let ids = all.with_history(|snapshot| snapshot.into_iter()
                    .flat_map(|snapshot| &snapshot.clips).take(1000).map(|clip| clip.id.clone()).collect());
                all.checked_clips.set(ids);
            })
        }))
        .child(when({let ui=ui.clone(); move || !ui.checked_clips.with(|checked| checked.is_empty())}, move || {
            let clear=clear.clone(); let delete=delete.clone(); let count=count.clone();
            view().flex_row().flex_wrap().gap_2().items_center()
                .child(hint(move || crate::l10n::message("已选 {0} 条", &[("0", count.checked_clips.with(|checked| checked.len()).to_string())])))
                .child(quiet_action("取消选择", move || clear.checked_clips.set(Default::default())))
                .child(action("删除所选", false, move || {
                    let ids=delete.checked_clips.get(); let ui=delete.clone();
                    let answer=alert_dialog().title(crate::l10n::tr("删除所选记录？"))
                        .description(crate::l10n::tr("将逐条删除选中的记录，并同步删除状态；失败的条目会显示错误提示。"))
                        .cancel("cancel", crate::l10n::tr("取消")).destructive("delete", crate::l10n::tr("删除所选")).show();
                    spawn(async move {if answer.await.is_ok_and(|answer| answer.action.as_deref()==Some("delete")) {
                        ui.send(Command::DeleteMany(ids.into_iter().collect()));
                        ui.checked_clips.set(Default::default());
                    }});
                }).border_color(move || theme().destructive))
        }))
}
fn relative_time(timestamp: i64) -> String {
    let elapsed = yank_core::now_ts().saturating_sub(timestamp).max(0);
    let (source, count) = match elapsed {
        0..60 => return crate::l10n::tr("刚刚"),
        60..3600 => ("{0} 分钟前", elapsed / 60),
        3600..86400 => ("{0} 小时前", elapsed / 3600),
        _ => ("{0} 天前", elapsed / 86400),
    };
    crate::l10n::render(&crate::l10n::message(source, &[("0", count.to_string())]))
}

fn compact_preview(value: &str) -> String {
    value
        .split_whitespace()
        .flat_map(|word| std::iter::once(' ').chain(word.chars()))
        .skip(1)
        .take(160)
        .collect()
}

fn png_url(clip: &Clip) -> Option<String> {
    use base64::Engine;
    let png = clip
        .formats
        .iter()
        .find(|format| format.mime.as_deref() == Some("image/png") && !format.data.is_empty())?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&png.data)
    ))
}

fn delete_clip(ui: Ui, clip: Clip) {
    let answer = alert_dialog()
        .title(crate::l10n::tr("删除这条记录？"))
        .description(crate::l10n::tr(
            "删除状态会同步到已配对设备；启用服务器存储时也会同步到服务器。请确认后删除。",
        ))
        .cancel("cancel", crate::l10n::tr("取消"))
        .destructive("delete", crate::l10n::tr("删除记录"))
        .show();
    spawn(async move {
        if answer
            .await
            .is_ok_and(|answer| answer.action.as_deref() == Some("delete"))
        {
            ui.send(Command::Delete(clip.id.clone()));
            if ui.selected.get() == clip.id {
                ui.selected.set(String::new());
            }
            ui.drafts.update(|drafts| {
                drafts.remove(&clip.id);
            });
        }
    });
}

fn clip_art(clip: Memo<Option<Clip>>) -> impl IntoElement {
    dynamic(move || {
        let Some(clip) = clip.get() else {
            return view().into_element();
        };
        if clip.kind == "color"
            && let Ok(color) = nsh_core::color::Hsla::parse_hex(clip.text.trim())
        {
            return view()
                .w(px(32.0))
                .h(px(32.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(move || theme().border)
                .bg(color)
                .into_element();
        }
        if clip.kind == "image"
            && let Some(url) = png_url(&clip)
        {
            return image(url)
                .w(px(32.0))
                .h(px(32.0))
                .rounded(px(6.0))
                .into_element();
        }
        view()
            .w(px(32.0))
            .h(px(32.0))
            .items_center()
            .justify_center()
            .child(icon(yank_core::icons::kind(&clip.kind)))
            .into_element()
    })
}

fn clip_row(ui: Ui, at: Position) -> impl IntoElement {
    let minute = ui.minute;
    let current = computed({
        let ui = ui.clone();
        move || {
            ui.with_history(|snapshot| {
                snapshot.and_then(|snapshot| snapshot.clips.get(at.index()).cloned())
            })
        }
    });
    let choose = ui.clone();
    let selected = ui.clone();
    let focused = ui.clone();
    let row_ref = element_ref();
    let row_focused = signal(false);
    let focus_row = ui.focus_row;
    effect(move || {
        if let Some(id) = focus_row.get()
            && current.with(|clip| clip.as_ref().is_some_and(|clip| clip.id == id))
        {
            focus_row.set(None);
            if row_ref.node().is_some() {
                row_ref.focus();
            } else {
                // A restored virtual row can run its first effect before its ref is attached.
                request_animation_frame(move |_| {
                    if current.with(|clip| clip.as_ref().is_some_and(|clip| clip.id == id)) {
                        row_ref.focus();
                    }
                });
            }
        }
    });
    row_ref.on_focus_in(move || {
        row_focused.set(true);
        if let Some(clip) = current.get() {
            focused.inspect(clip.id);
        }
    });
    row_ref.on_focus_out(move || row_focused.set(false));
    let paste = ui.clone();
    effect(move || {
        if is_desktop() && row_focused.get() {
            for (key, delta) in [("arrowdown", 1), ("arrowup", -1)] {
                let ui = paste.clone();
                on_key_with(
                    key,
                    KeyOptions {
                        when: nsh_core::keymap::When::NotEditing,
                        repeat: true,
                        ..Default::default()
                    },
                    move |_| navigate(&ui, delta, true),
                );
            }
            for (key, format) in [
                ("enter", WriteFormat::Original),
                ("shift+enter", WriteFormat::PlainText),
            ] {
                let ui = paste.clone();
                on_key_with(
                    key,
                    KeyOptions {
                        when: nsh_core::keymap::When::NotEditing,
                        for_focus: true,
                        ..Default::default()
                    },
                    move |_| desktop::paste_selected(&ui, Some(at.index()), format),
                );
            }
            let ui = paste.clone();
            on_key_with(
                "space",
                KeyOptions {
                    when: nsh_core::keymap::When::NotEditing,
                    for_focus: true,
                    ..Default::default()
                },
                move |_| {
                    if let Some(clip) = current.get() {
                        ui.inspect(clip.id);
                        ui.open_preview();
                    }
                },
            );
        }
    });
    let trigger = nsh_base::button()
        .element_ref(&row_ref)
        .on_press(move || {
            if let Some(clip) = current.get() {
                choose.choose(clip);
            }
        })
        .flex_row()
        .items_center()
        .gap_2()
        .px_3()
        .py_2()
        .h(px(64.0))
        .min_w_0()
        .rounded(px(10.0))
        .border_1()
        .border_l(px(3.0))
        .border_color(move || {
            if current
                .get()
                .is_some_and(|clip| clip.id == selected.selected.get())
            {
                theme().primary
            } else {
                theme().border
            }
        })
        .bg({
            let ui = ui.clone();
            move || {
                if current.get().is_some_and(|clip| clip.id == ui.copied.get()) {
                    theme().primary.opacity(0.18)
                } else if current
                    .get()
                    .is_some_and(|clip| clip.id == ui.selected.get())
                {
                    theme().accent
                } else {
                    theme().card
                }
            }
        })
        .hover(|style| style.bg(theme().muted))
        .active(|style| style.bg(theme().accent))
        .transition_colors()
        .duration(move || if reduce_motion() { 0.0_f32 } else { 120.0_f32 })
        .focus_visible(|style| style.outline(px(3.0)).outline_color(theme().ring))
        .selected(move || {
            current
                .get()
                .is_some_and(|clip| clip.id == ui.selected.get())
        })
        .accessibility_label(move || {
            current
                .get()
                .map(|clip| SharedString::from(clip.description))
        })
        .child(clip_art(current))
        .child(
            view()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            text(move || {
                                current
                                    .get()
                                    .map(|clip| compact_preview(&clip.description))
                                    .unwrap_or_default()
                            })
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .flex_1()
                            .min_w_0()
                            .truncate(),
                        )
                        .child(when(
                            move || current.get().is_some_and(|clip| clip.pinned),
                            || icon("star"),
                        ))
                        .child(
                            text(move || {
                                minute.get();
                                current
                                    .get()
                                    .map(|clip| relative_time(clip.updated_at))
                                    .unwrap_or_default()
                            })
                            .text_xs()
                            .text_color(move || theme().muted_foreground),
                        ),
                )
                .child(
                    text(move || {
                        current
                            .get()
                            .map(|clip| {
                                if clip.text.is_empty() {
                                    kind_label(&clip.kind)
                                } else {
                                    compact_preview(&clip.text)
                                }
                            })
                            .unwrap_or_default()
                    })
                    .text_xs()
                    .number_of_lines(2u32)
                    .max_h(px(30.0))
                    .text_color(move || theme().muted_foreground)
                    .font_family(move || {
                        if current
                            .get()
                            .is_some_and(|clip| matches!(clip.kind.as_str(), "code" | "color"))
                        {
                            "monospace"
                        } else {
                            "system-ui"
                        }
                    }),
                ),
        )
        .child(when(
            move || is_desktop() && at.index() < 10,
            move || {
                keycap(move || {
                    format!(
                        "{}{}",
                        if apple_keys() { "⌘" } else { "⌃" },
                        (at.index() + 1) % 10
                    )
                })
            },
        ));
    let copy = ui.clone();
    let pin = ui.clone();
    let delete = ui.clone();
    let menu = if is_desktop() {
        nsh_base::context_menu()
            .trigger(view().child(trigger))
            .popup_style(|style| {
                style
                    .bg(theme().color("surface-raised").unwrap_or(theme().card))
                    .border_1()
                    .border_color(theme().border)
                    .rounded(px(theme().number("radius-overlay").unwrap_or(14.0)))
                    .p_2()
                    .shadow_md()
            })
            .child(controls::menu_command("复制", "copy", move || {
                if let Some(clip) = current.get() {
                    copy.send(Command::CopySaved(clip.id));
                }
            }))
            .child(plain_paste_menu_item(ui.clone(), current))
            .child(controls::menu_command(
                move || {
                    crate::l10n::tr(if current.get().is_some_and(|clip| clip.pinned) {
                        "取消收藏"
                    } else {
                        "收藏"
                    })
                },
                "star",
                move || {
                    if let Some(clip) = current.get() {
                        pin.send(Command::Pin(clip.id));
                    }
                },
            ))
            .child(controls::menu_command("删除记录", "trash", move || {
                if let Some(clip) = current.get() {
                    delete_clip(delete.clone(), clip);
                }
            }))
            .into_element()
    } else {
        trigger.into_element()
    };
    let copy = ui.clone();
    let pin = ui.clone();
    let delete = ui.clone();
    let check = ui.clone();
    let change = ui.clone();
    view()
        .relative()
        .group()
        .flex_row()
        .items_center()
        .gap_1()
        .pb(px(6.0))
        .child(
            nsh_base::checkbox()
                .checked(move || {
                    current.get().is_some_and(|clip| {
                        check
                            .checked_clips
                            .with(|checked| checked.contains(&clip.id))
                    })
                })
                .accessibility_label(move || {
                    current.get().map(|clip| {
                        SharedString::from(format!(
                            "{}: {}",
                            crate::l10n::tr("选择记录"),
                            clip.description
                        ))
                    })
                })
                .on_change(move |checked: &bool| {
                    if let Some(clip) = current.get() {
                        change.checked_clips.update(|selection| {
                            if *checked {
                                selection.insert(clip.id);
                            } else {
                                selection.remove(&clip.id);
                            }
                        });
                    }
                })
                .w(move || px(if is_desktop() { 24.0 } else { 44.0 }))
                .h(move || px(if is_desktop() { 32.0 } else { 48.0 }))
                .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring))
                .items_center()
                .justify_center()
                .child(
                    text({
                        let ui = ui.clone();
                        move || {
                            if current.get().is_some_and(|clip| {
                                ui.checked_clips.with(|checked| checked.contains(&clip.id))
                            }) {
                                "☑"
                            } else {
                                "□"
                            }
                        }
                    })
                    .text_color(move || theme().primary),
                ),
        )
        .child(view().flex_1().min_w_0().child(menu))
        .when(is_desktop(), |row| {
            row.child(
                view()
                    .absolute()
                    .right(px(44.0))
                    .bottom(px(10.0))
                    .flex_row()
                    .gap_1()
                    .opacity(0.0)
                    .group_hover(|style| style.opacity(1.0))
                    .group_focus_within(|style| style.opacity(1.0))
                    .bg(move || theme().card)
                    .rounded(px(6.0))
                    .shadow_sm()
                    .child(controls::tool("复制", "copy", move || {
                        if let Some(clip) = current.get() {
                            copy.send(Command::CopySaved(clip.id));
                        }
                    }))
                    .child(controls::tool(
                        move || {
                            crate::l10n::tr(if current.get().is_some_and(|clip| clip.pinned) {
                                "取消收藏"
                            } else {
                                "收藏"
                            })
                        },
                        "star",
                        move || {
                            if let Some(clip) = current.get() {
                                pin.send(Command::Pin(clip.id));
                            }
                        },
                    ))
                    .child(controls::tool("删除记录", "trash", move || {
                        if let Some(clip) = current.get() {
                            delete_clip(delete.clone(), clip);
                        }
                    })),
            )
        })
}
fn plain_paste_menu_item(ui: Ui, current: Memo<Option<Clip>>) -> impl IntoElement {
    when(
        move || {
            is_desktop()
                && current.with(|clip| clip.as_ref().is_some_and(|clip| !clip.text.is_empty()))
        },
        move || {
            let ui = ui.clone();
            controls::menu_command(
                if crate::worker::can_simulate_paste() {
                    "粘贴为纯文本（Shift+Enter）"
                } else {
                    "复制为纯文本（Shift+Enter）"
                },
                "file-text",
                move || {
                    current.with(|clip| {
                        if let Some(clip) = clip {
                            desktop::paste_record(&ui, clip, WriteFormat::PlainText);
                        }
                    });
                },
            )
        },
    )
}

fn details(ui: Ui) -> impl IntoElement {
    let empty = ui.clone();
    let selected = ui.clone();
    view()
        .flex_1()
        .child(when(
            move || empty.selected().is_none(),
            || {
                surface()
                    .child(title("内容详情"))
                    .child(hint("选择一条记录，查看完整内容。"))
            },
        ))
        .child(when(
            move || selected.selected().is_some(),
            move || detail_editor(ui.clone()),
        ))
}
fn detail_editor(ui: Ui) -> impl IntoElement {
    let minute = ui.minute;
    let current = computed({
        let ui = ui.clone();
        move || ui.selected()
    });
    let read = ui.clone();
    let write = ui.clone();
    let board = ui.clone();
    let set_board = ui.clone();
    let editing = ui.clone();
    let save = ui.clone();
    let discard = ui.clone();
    let copy = ui.clone();
    let paste = ui.clone();
    let pin = ui.clone();
    let queue = ui.clone();
    let float = ui.clone();
    let preview = ui.clone();
    let delete = ui.clone();
    let more = ui.clone();
    let ditto = ui.clone();
    let metadata = ui.clone();
    view()
        .flex_1()
        .min_h_0()
        .gap_2()
        .child(
            scroll().flex_1().min_h_0().child(
                surface()
                    .child(
                        view()
                            .flex_row()
                            .gap_2()
                            .items_center()
                            .child(clip_art(current))
                            .child(
                                view()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        text(move || {
                                            current
                                                .get()
                                                .map(|clip| compact_preview(&clip.description))
                                                .unwrap_or_default()
                                        })
                                        .text_base()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .number_of_lines(2u32),
                                    )
                                    .child(hint(move || {
                                        minute.get();
                                        current
                                            .get()
                                            .map(|clip| {
                                                format!(
                                                    "{} · {}",
                                                    kind_label(&clip.kind),
                                                    relative_time(clip.updated_at)
                                                )
                                            })
                                            .unwrap_or_default()
                                    })),
                            ),
                    )
                    .child(
                        view()
                            .flex_row()
                            .gap_2()
                            .child(when(
                                || is_desktop() && crate::worker::can_simulate_paste(),
                                move || {
                                    let ui = paste.clone();
                                    action("粘贴到原应用", true, move || {
                                        if let Some(clip) = ui.selected() {
                                            desktop::paste_record(
                                                &ui,
                                                &clip,
                                                WriteFormat::Original,
                                            );
                                        }
                                    })
                                },
                            ))
                            .child(when(
                                || is_desktop() && crate::worker::can_simulate_paste(),
                                {
                                    let copy = copy.clone();
                                    move || {
                                        let copy = copy.clone();
                                        icon_action("复制", "copy", false, move || copy.copy())
                                    }
                                },
                            ))
                            .child(when(
                                || !is_desktop() || !crate::worker::can_simulate_paste(),
                                move || {
                                    let copy = copy.clone();
                                    action("复制", true, move || copy.copy())
                                },
                            )),
                    )
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .flex_wrap()
                            .gap_1()
                            .child(
                                view()
                                    .rounded(px(6.0))
                                    .bg(move || {
                                        if current.get().is_some_and(|clip| clip.pinned) {
                                            theme().accent
                                        } else {
                                            theme().card
                                        }
                                    })
                                    .child(controls::tool(
                                        move || {
                                            crate::l10n::tr(
                                                if current.get().is_some_and(|clip| clip.pinned) {
                                                    "取消收藏"
                                                } else {
                                                    "收藏"
                                                },
                                            )
                                        },
                                        "star",
                                        move || {
                                            if let Some(clip) = pin.selected() {
                                                pin.send(Command::Pin(clip.id));
                                            }
                                        },
                                    )),
                            )
                            .child(controls::tool(
                                "加入顺序复制",
                                "list-ordered",
                                move || {
                                    if let Some(clip) = queue.selected() {
                                        queue.queue.update(|items| {
                                            if items.len() < 1000
                                                && !items.iter().any(|item| item.id == clip.id)
                                            {
                                                items.push(clip);
                                            }
                                        });
                                        queue.notice.set("已加入顺序复制".into());
                                    }
                                },
                            ))
                            .child(when(is_desktop, move || {
                                let ui = float.clone();
                                controls::tool("悬浮为置顶卡片", "monitor", move || {
                                    if let Some(clip) = ui.selected() {
                                        desktop::floating(ui.clone(), clip);
                                    }
                                })
                            }))
                            .child(controls::tool(
                                "Markdown / 代码预览",
                                "code",
                                move || preview.open_preview(),
                            ))
                            .child(quiet_action("编辑", move || editing.editing.set(true)))
                            .child(view().flex_1())
                            .child(view().text_color(move || theme().destructive).child(
                                controls::tool("删除记录", "trash", move || {
                                    if let Some(clip) = delete.selected() {
                                        delete_clip(delete.clone(), clip);
                                    }
                                }),
                            ))
                            .child(
                                nsh_base::menu()
                                    .trigger(quiet_action("更多", || {}))
                                    .popup_style(|style| {
                                        style
                                            .bg(theme()
                                                .color("surface-raised")
                                                .unwrap_or(theme().card))
                                            .border_1()
                                            .border_color(theme().border)
                                            .rounded(px(theme()
                                                .number("radius-overlay")
                                                .unwrap_or(14.0)))
                                            .p_2()
                                            .shadow_md()
                                    })
                                    .child(controls::menu_command(
                                        "记录信息",
                                        "file-text",
                                        move || more.detail_more.update(|value| *value = !*value),
                                    ))
                                    .child(plain_paste_menu_item(ui.clone(), current))
                                    .child(controls::menu_command(
                                        "发送到远端 Ditto",
                                        "arrow-right",
                                        move || {
                                            if let Some(clip) = ditto.selected() {
                                                ditto.send(Command::SendDitto(clip));
                                            }
                                        },
                                    )),
                            ),
                    )
                    .child(when(
                        move || current.get().is_some_and(|clip| clip.kind == "image"),
                        move || {
                            image(move || {
                                current
                                    .with(|clip| clip.as_ref().and_then(png_url))
                                    .unwrap_or_default()
                            })
                            .object_fit(nsh_core::ResizeMode::Contain)
                            .h(px(180.0))
                        },
                    ))
                    .child(when(
                        {
                            let ui = ui.clone();
                            move || !ui.editing.get()
                        },
                        move || {
                            text(move || current.get().map(|clip| clip.text).unwrap_or_default())
                                .text_sm()
                                .font_family(move || {
                                    if current.get().is_some_and(|clip| {
                                        matches!(clip.kind.as_str(), "code" | "color" | "files")
                                    }) {
                                        "monospace"
                                    } else {
                                        "system-ui"
                                    }
                                })
                        },
                    ))
                    .child(when(
                        {
                            let ui = ui.clone();
                            move || ui.editing.get()
                        },
                        {
                            let ui = ui.clone();
                            move || {
                                let read = read.clone();
                                let write = write.clone();
                                let board = board.clone();
                                let set_board = set_board.clone();
                                let copy = ui.clone();
                                view()
                                    .gap_3()
                                    .child(
                                        field(
                                            "编辑文字",
                                            move || {
                                                read.draft()
                                                    .map(|draft| draft.text)
                                                    .unwrap_or_default()
                                            },
                                            move |value| {
                                                write.edit_draft(|draft| draft.text = value.into())
                                            },
                                        )
                                        .multiline(true)
                                        .min_h(px(170.0))
                                        .readonly(
                                            move || {
                                                current
                                                    .get()
                                                    .is_none_or(|clip| !text_editable(&clip))
                                            },
                                        ),
                                    )
                                    .child(field(
                                        "收藏板名称",
                                        move || {
                                            board
                                                .draft()
                                                .map(|draft| draft.collection)
                                                .unwrap_or_default()
                                        },
                                        move |value| {
                                            set_board
                                                .edit_draft(|draft| draft.collection = value.into())
                                        },
                                    ))
                                    .child(hint("编辑文字后保存将以纯文本存储。"))
                                    .child(when(
                                        {
                                            let ui = ui.clone();
                                            move || {
                                                ui.dirty()
                                                    && current
                                                        .get()
                                                        .is_some_and(|clip| text_editable(&clip))
                                            }
                                        },
                                        move || {
                                            let ui = copy.clone();
                                            quiet_action("复制草稿文字", move || {
                                                if let Some(mut clip) =
                                                    ui.selected().filter(text_editable)
                                                    && let Some(draft) = ui.draft()
                                                {
                                                    clip.text = draft.text;
                                                    clip.formats =
                                                        vec![ClipFormat::text(&clip.text)];
                                                    ui.copy_clip(clip);
                                                    ui.notice.set(
                                                        "已复制草稿文字；尚未保存到记录".into(),
                                                    );
                                                }
                                            })
                                        },
                                    ))
                            }
                        },
                    ))
                    .child(when(
                        move || metadata.detail_more.get(),
                        move || {
                            view()
                                .gap_2()
                                .child(
                                    text(move || {
                                        current.get().map(|clip| clip.id).unwrap_or_default()
                                    })
                                    .text_xs()
                                    .font_family("monospace"),
                                )
                                .child(hint(move || {
                                    current
                                        .get()
                                        .map(|clip| {
                                            crate::l10n::message(
                                                "{0} · {1} 个格式",
                                                &[
                                                    ("0", kind_label(&clip.kind)),
                                                    ("1", clip.formats.len().to_string()),
                                                ],
                                            )
                                        })
                                        .unwrap_or_default()
                                }))
                        },
                    )),
            ),
        )
        .child(when(
            {
                let ui = ui.clone();
                move || ui.dirty()
            },
            move || {
                let save = save.clone();
                let discard = discard.clone();
                surface()
                    .child(hint("未保存 · 切换记录或返回后草稿仍保留"))
                    .child(
                        view()
                            .flex_row()
                            .gap_2()
                            .child(action("保存编辑", true, move || {
                                if let Some(clip) = save.selected()
                                    && let Some(draft) = save.draft()
                                {
                                    let content = if text_editable(&clip) {
                                        draft.text
                                    } else {
                                        clip.text.clone()
                                    };
                                    save.send(Command::Edit(clip.id, content, draft.collection));
                                }
                            }))
                            .child(quiet_action("放弃修改", move || {
                                let selected = discard.selected.get();
                                discard.drafts.update(|drafts| {
                                    drafts.remove(&selected);
                                });
                                discard.editing.set(false);
                            })),
                    )
            },
        ))
}
fn queue(ui: Ui) -> impl IntoElement {
    let count = ui.clone();
    let next = ui.clone();
    let clear = ui.clone();
    let list = ui.clone();
    let collecting = ui.clone();
    let set_collecting = ui.clone();
    let empty = computed({
        let ui = ui.clone();
        move || ui.queue.with(Vec::is_empty)
    });
    let collect = surface()
        .child(toggle("自动收集本机剪贴板", move || collecting.collecting.get(), move |enabled| {
            set_collecting.worker.shared.collecting.store(enabled, Ordering::Relaxed);
            set_collecting.collecting.set(enabled);
        }))
        .child(hint("开启后会收集当前剪贴板及后续本机捕获，最多 1000 条；同步历史不会加入。关闭后保留队列。安卓仅收集前台手动记录。"));
    let actions = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            action("复制下一条", true, move || {
                let clip = next.queue.with(|queue| queue.first().cloned());
                if let Some(clip) = clip {
                    next.queue.update(|queue| {
                        queue.remove(0);
                    });
                    next.queue_undo.set(Some(clip.clone()));
                    if is_desktop() {
                        next.send(Command::CopySaved(clip.id));
                    } else {
                        next.copy_clip(clip);
                    }
                }
            })
            .disabled(move || empty.get()),
        )
        .child(
            quiet_action("清空队列", move || {
                clear.queue_undo.set(None);
                clear.queue.set(Vec::new());
            })
            .disabled(move || empty.get()),
        )
        .child(when(
            {
                let ui = ui.clone();
                move || ui.queue_undo.with(Option::is_some)
            },
            {
                let ui = ui.clone();
                move || {
                    let ui = ui.clone();
                    quiet_action("撤销取出", move || {
                        if let Some(clip) = ui.queue_undo.get() {
                            ui.queue.update(|queue| {
                                if queue.len() < 1000
                                    && !queue.iter().any(|item| item.id == clip.id)
                                {
                                    queue.insert(0, clip);
                                }
                            });
                            ui.queue_undo.set(None);
                        }
                    })
                }
            },
        ));
    let summary = surface()
        .child(
            text(move || {
                crate::l10n::render(&crate::l10n::message(
                    "队列中还有 {0} 条",
                    &[("0", count.queue.with(Vec::len).to_string())],
                ))
            })
            .text_lg()
            .font_weight(FontWeight::SEMIBOLD),
        )
        .child(hint(
            "先把记录加入队列，再逐条复制。桌面可用全局快捷键把下一条粘贴到当前应用。",
        ))
        .child(actions);
    let rows = each(
        move || list.queue.get(),
        |clip: &Clip| clip.id.clone(),
        move |clip, at| {
            let remove = ui.clone();
            let up = ui.clone();
            let down = ui.clone();
            surface()
                .flex_row()
                .items_center()
                .gap_2()
                .py_2()
                .bg(move || {
                    if at.get() == 0 {
                        theme().accent
                    } else {
                        theme().card
                    }
                })
                .child(keycap(move || (at.get() + 1).to_string()))
                .child(
                    text(move || clip.get().description)
                        .text_sm()
                        .flex_1()
                        .min_w_0()
                        .truncate(),
                )
                .child(controls::tool("上移", "arrow-up", move || {
                    up.queue.update(|queue| {
                        let index = at.get();
                        if index > 0 && index < queue.len() {
                            queue.swap(index, index - 1);
                        }
                    });
                }))
                .child(controls::tool("下移", "arrow-down", move || {
                    down.queue.update(|queue| {
                        let index = at.get();
                        if index + 1 < queue.len() {
                            queue.swap(index, index + 1);
                        }
                    });
                }))
                .child(controls::tool("从队列移除", "trash", move || {
                    remove.queue.update(|queue| {
                        if at.get() < queue.len() {
                            queue.remove(at.get());
                        }
                    });
                }))
        },
    );
    scroll().flex_1().p_5().child(
        controls::page_column()
            .child(collect)
            .child(summary)
            .child(rows),
    )
}
fn pairing_code(input: &str) -> Option<String> {
    let code = input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>();
    (code.len() == 12 && code.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| code.to_ascii_uppercase())
}

fn devices(ui: Ui) -> impl IntoElement {
    let identity = ui.clone();
    let copy_code = ui.clone();
    let code = ui.clone();
    let value = ui.clone();
    let pair = ui.clone();
    let found = ui.clone();
    let trusted = ui.clone();
    let conflict = ui.clone();
    let instances = ui.clone();
    scroll().flex_1().p_5().child(
        controls::page_column()
            .child(
                surface()
                    .child(hint("本机设备码"))
                    .child(
                        text(move || {
                            identity.snapshot.with(|snapshot| {
                                snapshot
                                    .as_ref()
                                    .and_then(|snapshot| snapshot.identity.as_ref())
                                    .map(|peer| {
                                        peer.code
                                            .as_bytes()
                                            .chunks(4)
                                            .map(|part| String::from_utf8_lossy(part))
                                            .collect::<Vec<_>>()
                                            .join("-")
                                    })
                                    .unwrap_or_else(|| crate::l10n::tr("正在生成…"))
                            })
                        })
                        .text_2xl()
                        .font_family("monospace")
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().primary),
                    )
                    .child(icon_action("复制设备码", "copy", false, move || {
                        if let Some(code) = copy_code.snapshot.with(|snapshot| {
                            snapshot
                                .as_ref()
                                .and_then(|snapshot| snapshot.identity.as_ref())
                                .map(|peer| peer.code.clone())
                        }) {
                            set_clipboard(code);
                            copy_code.notice.set("已复制设备码".into());
                        }
                    }).self_start().disabled({ let ui = ui.clone(); move || ui.snapshot.with(|s| s.as_ref().is_none_or(|s| s.identity.is_none())) }))
                    .child(hint(
                        "设备互通与账号归属相互独立。配对前需要对方确认，可以选择不关联账号。",
                    )),
            )
            .child(
                surface()
                    .child(title("使用设备码配对"))
                    .child(field(
                        "输入对方的设备码",
                        move || code.code.get(),
                        move |s| value.code.set(s.to_uppercase()),
                    ))
                    .child(hint("设备码由 12 位十六进制字符组成，可以粘贴带连字符的设备码。"))
                    .child(action("请求配对", true, move || {
                        let u = pair.clone();
                        let Some(code) = pairing_code(&u.code.get()) else { return; };
                        let mut dialog = alert_dialog()
                            .title(crate::l10n::tr("使用设备码配对"))
                            .description(crate::l10n::tr(
                                "可以仅连接两台设备。账号关联需要单独同意。",
                            ))
                            .cancel("cancel", crate::l10n::tr("取消"))
                            .action("pair", crate::l10n::tr("仅设备互通"));
                        if !u.prefs.get().token.is_empty() {
                            dialog = dialog.action("account", crate::l10n::tr("邀请关联当前账号"));
                        }
                        let answer = dialog.show();
                        spawn(async move {
                            let choice = answer.await.ok().and_then(|a| a.action);
                            if matches!(choice.as_deref(), Some("pair" | "account")) {
                                u.send(Command::PairCode(
                                    code,
                                    choice.as_deref() == Some("account"),
                                    0,
                                ));
                            }
                        });
                    }).self_start().disabled({ let ui = ui.clone(); move || pairing_code(&ui.code.get()).is_none() || ui.pending() })),
            )
            .child(title("局域网 Yank 服务"))
            .child(when({let ui=ui.clone(); move || ui.snapshot.with(|s| s.as_ref().is_some_and(|s| s.servers.is_empty()))}, || hint("尚未发现局域网服务")))
            .child(each(
                move || {
                    instances.snapshot.with(|s| s.as_ref().map(|s| s.servers.clone()).unwrap_or_default())
                },
                |s: &crate::network::ServerInstance| s.url.clone(),
                {
                    let ui = ui.clone();
                    move |server: ReadSignal<crate::network::ServerInstance>, _| {
                        let ui = ui.clone();
                        surface()
                            .child(
                                text(move || {
                                    format!("{} · {}", server.get().name, server.get().url)
                                })
                                .text_sm(),
                            )
                            .child(action("选择是否关联账号", false, move || {
                                let selected = server.get();
                                let ui = ui.clone();
                                let answer = alert_dialog()
                                    .title(crate::l10n::tr("发现 Yank 服务"))
                                    .description(crate::l10n::render(&crate::l10n::message(
                                        "{0}\n可以登录关联账号，也可以只使用发现与中继。",
                                        &[("0", (selected.url).to_string())],
                                    )))
                                    .cancel("cancel", crate::l10n::tr("暂不使用"))
                                    .action("relay", crate::l10n::tr("仅使用发现与中继"))
                                    .action("login", crate::l10n::tr("登录并关联账号"))
                                    .show();
                                spawn(async move {
                                    let choice = answer.await.ok().and_then(|a| a.action);
                                    if choice.as_deref() == Some("relay") {
                                        let mut p = ui.prefs.get();
                                        p.detach_account();
                                        p.server_url = selected.url.clone();
                                        ui.save(p);
                                        ui.server.set(selected.url);
                                    } else if choice.as_deref() == Some("login") {
                                        ui.server.set(selected.url);
                                        ui.page.set("settings".into());
                                    }
                                });
                            }))
                    }
                },
            ))
            .child(title("发现的设备"))
            .child(when({let ui=ui.clone(); move || ui.snapshot.with(|s| s.as_ref().is_some_and(|s| s.discovered.is_empty()))}, || hint("尚未发现附近设备")))
            .child(each(
                move || {
                    found.snapshot.with(|s| s.as_ref().map(|s| s.discovered.clone()).unwrap_or_default())
                },
                |d: &crate::network::Discovered| d.peer.id.clone(),
                {
                    let ui = ui.clone();
                    move |peer: ReadSignal<crate::network::Discovered>, _| {
                        let p = peer;
                        let u = ui.clone();
                        surface()
                            .child(
                                text(move || {
                                    format!(
                                        "{} · {}",
                                        p.get().peer.name,
                                        crate::l10n::tr(&p.get().via)
                                    )
                                })
                                .text_base(),
                            )
                            .child(hint(move || p.get().peer.code))
                            .child(action("配对并选择关联方式", false, move || {
                                confirm_pair(u.clone(), p.get().peer)
                            }))
                    }
                },
            ))
            .child(title("已绑定设备"))
            .child(when({let ui=ui.clone(); move || ui.snapshot.with(|s| s.as_ref().is_some_and(|s| s.peers.is_empty()))}, || hint("还没有已绑定设备")))
            .child(each(
                move || {
                    trusted
                        .snapshot
                        .with(|s| s.as_ref().map(|s| s.peers.clone()).unwrap_or_default())
                },
                |p: &yank_core::Peer| p.id.clone(),
                {
                    let u = ui.clone();
                    move |peer: ReadSignal<yank_core::Peer>, _| {
                        let u = u.clone();
                        let status = u.clone();
                        surface()
                            .child(
                                view()
                                    .flex_row()
                                    .gap_2()
                                    .items_center()
                                    .child(icon("monitor"))
                                    .child(text(move || peer.get().name).text_sm()),
                            )
                            .child(hint(move || {
                                let nearby = status.snapshot.with(|snapshot| {
                                    snapshot.as_ref().is_some_and(|snapshot| {
                                        snapshot
                                            .discovered
                                            .iter()
                                            .any(|found| found.peer.id == peer.get().id)
                                    })
                                });
                                crate::l10n::tr(if nearby {
                                    "● 附近可发现"
                                } else {
                                    "○ 未在附近发现"
                                })
                            }))
                            .child(action("解除绑定", false, move || {
                                u.send(Command::Unpair(peer.get().id))
                            }))
                    }
                },
            ))
            .child(when({let ui = ui.clone(); move || ui.snapshot.with(|s| s.as_ref().is_some_and(|s| !s.conflicts.is_empty()))}, || {
                view().gap_1().child(title("并发修改的保留版本"))
                .child(hint("遇到同时编辑时会保留另一份内容。恢复会生成新版本，并同步到已连接设备。"))
            }))
            .child(each(
                move || {
                    conflict
                        .snapshot
                        .with(|s| s.as_ref().map(|s| s.conflicts.clone()).unwrap_or_default())
                },
                |p: &(String, String)| p.0.clone(),
                {
                    let u = ui.clone();
                    move |record: ReadSignal<(String, String)>, _| {
                        let u = u.clone();
                        surface()
                            .child(text(move || record.get().1).text_sm())
                            .child(action("恢复此版本", false, move || {
                                u.send(Command::Resolve(record.get().0))
                            }))
                    }
                },
            )),
    )
}
fn confirm_pair(ui: Ui, peer: yank_core::Peer) {
    let mut dialog = alert_dialog()
        .title(crate::l10n::render(&crate::l10n::message(
            "连接 {0}？",
            &[("0", (peer.name).to_string())],
        )))
        .description(crate::l10n::render(&crate::l10n::message(
            "请核对设备码 {0}。对方确认后可交换剪贴板数据；可以选择不关联账号。",
            &[("0", (peer.code).to_string())],
        )))
        .cancel("cancel", crate::l10n::tr("取消"))
        .action("pair", crate::l10n::tr("仅设备互通"));
    if !ui.prefs.get().token.is_empty() {
        dialog = dialog.action("account", crate::l10n::tr("邀请关联当前账号"));
    }
    let answer = dialog.show();
    spawn(async move {
        let choice = answer.await.ok().and_then(|a| a.action);
        if matches!(choice.as_deref(), Some("pair" | "account")) {
            let account = if choice.as_deref() == Some("account") {
                let p = ui.prefs.get();
                Some(Association {
                    server_url: p.server_url,
                    username: p.username,
                })
            } else {
                None
            };
            match ui.worker.shared.queue_pair(peer, account, None) {
                Ok(()) => ui.notice.set("配对请求已发送，等待对方确认。".into()),
                Err(error) => ui.alert.set(crate::l10n::message(
                    "无法发送配对请求：{error}",
                    &[("error", (error).to_string())],
                )),
            }
        }
    });
}
fn settings(ui: Ui) -> impl IntoElement {
    let server = ui.clone();
    let set_server = ui.clone();
    let username = ui.clone();
    let set_username = ui.clone();
    let password = ui.clone();
    let set_password = ui.clone();
    let login = ui.clone();
    let logout = ui.clone();
    let guest = ui.clone();
    let upload = ui.clone();
    let set_upload = ui.clone();
    let mut choices = nsh_base::radio_group().flex_row().flex_wrap().gap_1();
    for (label, mode) in [
        ("默认中继", "relay"),
        ("仅直连", "direct"),
        ("自动 NAT / 中继保底", "auto"),
    ] {
        let u = ui.clone();
        let checked = ui.clone();
        choices = choices.child(
            nsh_base::radio()
                .checked(move || checked.prefs.get().mode == mode)
                .on_change(move |_: &bool| {
                    let mut p = u.prefs.get();
                    p.mode = mode.into();
                    u.save(p);
                })
                .min_h(move || {
                    px(if is_desktop() && window().width.0 >= 850.0 {
                        36.0
                    } else {
                        48.0
                    })
                })
                .px_3()
                .py_2()
                .border_1()
                .rounded(move || theme().radius)
                .border_color(move || theme().border)
                .bg(move || theme().card)
                .checked_style(|style| style.bg(theme().accent).border_color(theme().primary))
                .focus_visible(|style| style.outline(px(2.0)).outline_color(theme().ring))
                .child(
                    text(move || crate::l10n::tr(label))
                        .text_sm()
                        .text_color(move || theme().foreground),
                ),
        );
    }
    let ditto = ui.clone();
    let set_ditto = ui.clone();
    let export = ui.clone();
    let import = ui.clone();
    view().flex_1().min_h_0().child(scroll().test_id("settings-scroll").flex_1().p_5().child(controls::page_column()
      .child(settings_search(ui.clone()))
      .child(view().app_class(settings_visibility(ui.clone(), "语言 / Language")).child(language_settings(ui.clone())))
      .child(view().app_class(settings_visibility(ui.clone(), "自动清理历史")).child(cleanup_settings(ui.clone())))
      .child(view().app_class(settings_visibility(ui.clone(), "历史显示范围")).child(history_settings(ui.clone())))
      .child(when(is_desktop, { let ui=ui.clone(); move || desktop_settings(ui.clone()) }))
      .child(surface().app_class(settings_visibility(ui.clone(), "这台设备")).child(title("这台设备"))
        .child(pref_text(ui.clone(), "设备名称", "保存设备名称", |p|p.device_name.clone(), |p,v|p.device_name=v.into()))
        .child(appearance_choices(ui.clone())))
      .child(surface().app_class(settings_visibility(ui.clone(), "账号登录（可选）")).child(title("账号登录（可选）"))
        .child(hint("离线记录不需要账号。登录用于发现同账号设备；服务器存储仍需单独启用。"))
        .child(field("服务器地址，例如 https://yank.example.com",move||server.server.get(),move|s|set_server.server.set(s.into())))
        .child(field("用户名",move||username.username.get(),move|s|set_username.username.set(s.into())))
        .child(field("密码",move||password.password.get(),move|s|set_password.password.set(s.into())).masked(true))
        .child(action("登录并关联此设备",true,move||{login.send(Command::Login(login.server.get(),login.username.get(),login.password.get(),0));}).disabled({let ui=ui.clone();move||ui.pending()}))
        .child(form_feedback(ui.clone()))
        .child(action("仅使用发现与中继，不关联账号",false,move||{let mut p=guest.prefs.get();p.detach_account();p.server_url=guest.server.get();guest.save(p);}))
        .child(action("退出账号，继续离线使用",false,move||logout.send(Command::Logout))))
      .child(surface().app_class(settings_visibility(ui.clone(), "数据存储")).child(title("数据存储"))
        .child(toggle("上传并保存在服务端",move||upload.prefs.get().upload,move|enabled|{
            if enabled {if set_upload.prefs.get().token.is_empty(){set_upload.notice.set("请先登录账号；本地历史仍可正常使用。".into());return;}
                let u=set_upload.clone();let answer=alert_dialog().title(crate::l10n::tr("启用服务器存储？")).description(crate::l10n::tr("本机历史及后续修改将上传到当前账号的服务器存储。设备中继不需要此选项。关闭后，已上传内容仍保留在服务器。")).cancel("cancel",crate::l10n::tr("取消")).action("enable",crate::l10n::tr("启用存储")).show();
                spawn(async move{if answer.await.is_ok_and(|a|a.action.as_deref()==Some("enable")){let mut p=u.prefs.get();p.upload=true;u.save(p);}});
            }else{let mut p=set_upload.prefs.get();p.upload=false;set_upload.save(p);}
        }))
        .child(hint("默认关闭。关闭后不再上传新数据，已发出的请求可能完成；已有远端数据请在管理页删除。")))
      .child(surface().app_class(settings_visibility(ui.clone(), "设备传输方式")).child(title("设备传输方式")).child(choices)
        .child(hint("仅直连不经过中继；自动模式尝试 NAT 穿透并保留中继回退。实际链路状态显示在窗口底部。"))
        .child(pref_text(ui.clone(), "中继地址（留空使用服务器提供的地址）", "保存中继地址", |p|p.relay_url.clone(), |p,v|p.relay_url=v.into())))
      .child(surface().app_class(settings_visibility(ui.clone(), "Ditto 插件（rutis）")).child(title("Ditto 插件（rutis）"))
        .child(toggle("接收 Ditto 推送",move||ditto.prefs.get().ditto_enabled,move|enabled|{let mut p=set_ditto.prefs.get();p.ditto_enabled=enabled;set_ditto.save(p);}))
        .child(pref_text(ui.clone(), "Ditto 监听地址", "保存 Ditto 监听地址", |p|p.ditto_listen.clone(), |p,v|p.ditto_listen=v.into()))
        .child(pref_text(ui.clone(), "Ditto 共享密码", "保存 Ditto 共享密码", |p|p.ditto_password.clone(), |p,v|p.ditto_password=v.into()).masked(true))
        .child(pref_text(ui.clone(), "远端 Ditto 地址（主机:端口）", "保存远端 Ditto 地址", |p|p.ditto_remote.clone(), |p,v|p.ditto_remote=v.into()))
        .child(hint("默认关闭，监听本机 23443。接收远端推送时，请在 Ditto 中填写本机可达地址和相同共享密码。")))
      .child(view().app_class(settings_visibility(ui.clone(), "桌面快捷键与面板 · 剪贴板与备份设置 · 排除的应用（每行一个）")).child(extra_preferences(ui.clone())))
      .child(surface().app_class(settings_visibility(ui.clone(), "隐私与备份")).child(title("隐私与备份"))
        .child(hint("安卓采用前台手动记录，遵循系统剪贴板访问限制。排除表达式匹配的文字不会进入历史。"))
        .child(pref_text(ui.clone(), "排除内容的正则表达式（可留空）", "保存排除正则", |p|p.exclude_pattern.clone(), |p,v|p.exclude_pattern=v.into()))
        .child(action("导出全部本地记录",false,move||{let u=export.clone(); if u.pending() {return;} u.picking.set(true); spawn(async move{let result=pick_save_path(nsh_core::file_dialog::SaveDialog::new().file_name("yank-backup.json")).await;u.picking.set(false);match result {Ok(Some(path))=>u.send(Command::Export(path)),Err(error)=>u.alert.set(crate::l10n::message("无法选择导出文件：{error}", &[("error", (error).to_string())])),_=>{}}});}))
        .child(action("导入备份",false,move||{let u=import.clone(); if u.pending() {return;} u.picking.set(true); spawn(async move{let result=pick_paths(nsh_core::file_dialog::OpenDialog::files()).await;u.picking.set(false);match result {Ok(Some(paths))=>{if let Some(path)=paths.into_iter().next(){u.send(Command::Import(path));}},Err(error)=>u.alert.set(crate::l10n::message("无法选择导入文件：{error}", &[("error", (error).to_string())])),_=>{}}});}).disabled({let ui=ui.clone();move||ui.pending()}))
        .child(recovery_controls(ui.clone()))
        .child(form_feedback(ui.clone()))))).child(preferences_save_bar(ui))
}

fn preview(ui: Ui) -> impl IntoElement {
    let back = ui.clone();
    let back_label = ui.preview_from_detail;
    let label = ui.clone();
    let selected = ui.clone();
    view()
        .flex_1()
        .min_h_0()
        .p_4()
        .gap_3()
        .child(
            action(
                move || {
                    crate::l10n::tr(if back_label.get() {
                        "返回详情"
                    } else {
                        "返回历史"
                    })
                },
                false,
                move || {
                    back.back();
                },
            )
            .self_start(),
        )
        .child(
            scroll().flex_1().min_h_0().child(
                controls::page_column().child(
                    surface()
                        .child(
                            text(move || {
                                label
                                    .selected()
                                    .map(|clip| clip.description)
                                    .unwrap_or_default()
                            })
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(when(
                            move || selected.selected().is_some_and(|clip| clip.kind == "image"),
                            {
                                let ui = ui.clone();
                                move || {
                                    let ui = ui.clone();
                                    image(move || {
                                        ui.selected().as_ref().and_then(png_url).unwrap_or_default()
                                    })
                                    .object_fit(nsh_core::ResizeMode::Contain)
                                    .w_full()
                                    .h(move || px((window().height.0 * 0.55).clamp(160.0, 540.0)))
                                }
                            },
                        ))
                        .child(
                            safe_text_view()
                                .markdown(move || {
                                    ui.selected().map(|clip| SharedString::from(clip.text))
                                })
                                .selectable(true)
                                .text_color(move || theme().foreground),
                        ),
                ),
            ),
        )
}
fn smart_editor(ui: Ui) -> impl IntoElement {
    let name = ui.clone();
    let set = ui.clone();
    let save = ui.clone();
    let back = ui.clone();
    let remove = ui.clone();
    scroll().flex_1().p_5().child(
        surface()
            .max_w(px(720.0))
            .self_center()
            .child(title("智能列表"))
            .child(hint("保存当前关键词和内容类型，之后一键打开。"))
            .child(field(
                "列表名称",
                move || name.smart_name.get(),
                move |s| set.smart_name.set(s.into()),
            ))
            .child(smart_range_choices(ui.clone()))
            .child(action("保存智能列表", true, move || {
                let title = save.smart_name.get();
                if title.trim().is_empty() {
                    save.notice.set("请输入列表名称".into());
                    return;
                }
                let filter = save.filter.get();
                let previous = save.snapshot.with(|s| {
                    s.as_ref().and_then(|s| {
                        s.views
                            .iter()
                            .find(|v| format!("smart:{}", v.id) == filter)
                            .cloned()
                    })
                });
                let filter = previous.map_or(filter, |view| view.filter);
                save.send(Command::SaveView(yank_core::SavedView {
                    id: yank_core::new_id(),
                    name: title,
                    query: save.query.get(),
                    filter,
                    days: save.smart_days.get(),
                    icon: "list".into(),
                }));
                save.smart_name.set(String::new());
                save.page.set("history".into());
            }))
            .child(when(
                {
                    let ui = ui.clone();
                    move || ui.filter.get().starts_with("smart:")
                },
                move || {
                    let remove = remove.clone();
                    action("删除当前智能列表", false, move || {
                        if let Some(id) = remove.filter.get().strip_prefix("smart:") {
                            remove.send(Command::RemoveView(id.into()));
                            remove.search(String::new(), "all".into());
                            remove.page.set("history".into());
                        }
                    })
                },
            ))
            .child(action("返回历史", false, move || {
                back.page.set("history".into())
            })),
    )
}

fn history_settings(ui: Ui) -> impl IntoElement {
    use yank_core::history::HistoryRange;
    let mut choices = nsh_base::radio_group().flex_row().flex_wrap().gap_2();
    for (label, range) in [
        ("当天", HistoryRange::Today),
        ("近 1 天", HistoryRange::Day1),
        ("近 2 天", HistoryRange::Day2),
        ("近 3 天", HistoryRange::Day3),
        ("近 4 天", HistoryRange::Day4),
        ("近 5 天", HistoryRange::Day5),
        ("本周", HistoryRange::Week),
        ("本月", HistoryRange::Month),
        ("不限日期", HistoryRange::All),
    ] {
        let selected = ui.clone();
        let change = ui.clone();
        choices = choices.child(
            nsh_base::radio()
                .checked(move || selected.prefs.get().history_range == range)
                .on_change(move |_: &bool| {
                    let mut prefs = change.prefs.get();
                    prefs.history_range = range;
                    change.limit.set(100);
                    change.save(prefs);
                })
                .min_h(move || {
                    px(if is_desktop() && window().width.0 >= 850.0 {
                        36.0
                    } else {
                        48.0
                    })
                })
                .px_3()
                .py_2()
                .border_1()
                .rounded(move || theme().radius)
                .border_color(move || theme().border)
                .bg(move || theme().card)
                .checked_style(|style| style.bg(theme().accent).border_color(theme().primary))
                .focus_visible(|style| style.outline(px(2.0)).outline_color(theme().ring))
                .child(text(move || crate::l10n::tr(label)).text_sm()),
        );
    }
    surface().child(title("历史显示范围"))
        .child(hint("默认显示最近 3 天；加载更早可继续浏览。搜索和收藏始终覆盖全部历史。此设置不会删除记录。"))
        .child(choices)
        .child(hint("粘贴或复制后在本机提前显示，不修改内容或同步版本。"))
}

fn desktop_settings(ui: Ui) -> impl IntoElement {
    let mut panel = surface()
        .app_class(settings_visibility(ui.clone(), "窗口与启动"))
        .child(title("窗口与启动"))
        .child(hint("窗口样式"));
    let mut styles = nsh_base::radio_group().flex_row().flex_wrap().gap_2();
    for (label, style) in [
        ("系统窗口按钮", yank_core::WindowStyle::System),
        ("红绿灯窗口按钮", yank_core::WindowStyle::TrafficLights),
    ] {
        let selected = ui.clone();
        let change = ui.clone();
        styles = styles.child(
            nsh_base::radio()
                .checked(move || selected.prefs.get().window_style == style)
                .on_change(move |_: &bool| {
                    let mut prefs = change.prefs.get();
                    prefs.window_style = style;
                    change.save(prefs);
                })
                .min_h(move || {
                    px(if is_desktop() && window().width.0 >= 850.0 {
                        36.0
                    } else {
                        48.0
                    })
                })
                .px_3()
                .py_2()
                .border_1()
                .rounded(move || theme().radius)
                .border_color(move || theme().border)
                .bg(move || theme().card)
                .checked_style(|style| style.bg(theme().accent).border_color(theme().primary))
                .focus_visible(|style| style.outline(px(2.0)).outline_color(theme().ring))
                .child(text(move || crate::l10n::tr(label)).text_sm()),
        );
    }
    panel = panel.child(styles).child(hint("关闭窗口时"));
    let mut choices = nsh_base::radio_group().flex_row().flex_wrap().gap_2();
    for (label, behavior) in [
        ("每次询问", yank_core::CloseBehavior::Ask),
        ("最小化并继续运行", yank_core::CloseBehavior::Minimize),
        ("退出程序", yank_core::CloseBehavior::Quit),
    ] {
        let selected = ui.clone();
        let change = ui.clone();
        choices = choices.child(
            nsh_base::radio()
                .checked(move || selected.prefs.get().close_behavior == behavior)
                .on_change(move |_: &bool| {
                    let mut prefs = change.prefs.get();
                    prefs.close_behavior = behavior;
                    change.save(prefs);
                })
                .min_h(move || {
                    px(if is_desktop() && window().width.0 >= 850.0 {
                        36.0
                    } else {
                        48.0
                    })
                })
                .px_3()
                .py_2()
                .border_1()
                .rounded(move || theme().radius)
                .border_color(move || theme().border)
                .bg(move || theme().card)
                .checked_style(|style| style.bg(theme().accent).border_color(theme().primary))
                .focus_visible(|style| style.outline(px(2.0)).outline_color(theme().ring))
                .child(text(move || crate::l10n::tr(label)).text_sm()),
        );
    }
    panel
        .child(choices)
        .child(hint(
            "最小化后继续记录与同步；退出会停止后台任务。选择会被记住，也可在设置中修改。",
        ))
        .child(pref_toggle(
            ui,
            "登录系统时启动",
            |prefs| prefs.launch_at_login,
            |prefs, enabled| prefs.launch_at_login = enabled,
        ))
        .child(hint("开机启动后在后台运行，可从托盘或快捷键打开。"))
}

fn form_feedback(ui: Ui) -> impl IntoElement {
    let message = ui.clone();
    text(move || message.feedback())
        .text_sm()
        .text_color(move || {
            if ui.snapshot.with(|snapshot| {
                snapshot
                    .as_ref()
                    .is_some_and(|snapshot| !snapshot.error.is_empty())
            }) {
                theme().destructive
            } else {
                theme().muted_foreground
            }
        })
}

fn safe_text_view() -> nsh_base::TextViewElement {
    nsh_base::text_view()
        .options(nsh_base::text_view::MarkdownOptions {
            html: false,
            ..Default::default()
        })
        .render_image(|_: &nsh_base::text_view::Image| {
            hint("图片已阻止加载 · 预览不会请求远端图片")
        })
}

fn lists(ui: Ui) -> impl IntoElement {
    let views = ui.clone();
    let boards = ui.clone();
    let select = ui.clone();
    let boardselect = ui.clone();
    scroll().flex_1().p_4().child(
        surface()
            .max_w(px(720.0))
            .self_center()
            .child(title("列表与收藏板"))
            .child(hint("智能列表"))
            .child(each(
                move || {
                    views
                        .snapshot
                        .with(|s| s.as_ref().map(|s| s.views.clone()).unwrap_or_default())
                },
                |v: &yank_core::SavedView| v.id.clone(),
                move |item, _| {
                    let ui = select.clone();
                    action(
                        move || saved_view_label(&item.get()),
                        false,
                        move || ui.open_saved_search(item.get()),
                    )
                },
            ))
            .child(hint("收藏板"))
            .child(each(
                move || {
                    boards
                        .snapshot
                        .with(|s| s.as_ref().map(|s| s.boards.clone()).unwrap_or_default())
                },
                |v: &String| v.clone(),
                move |item, _| {
                    let ui = boardselect.clone();
                    action(
                        move || item.get(),
                        false,
                        move || {
                            let filter = item.get();
                            ui.page.set("history".into());
                            ui.search(ui.query.get(), filter);
                        },
                    )
                },
            )),
    )
}

#[derive(Clone, Copy)]
struct PreferenceBinding {
    get: fn(&Preferences) -> String,
    set: fn(&mut Preferences, &str),
}

fn pref_text(
    ui: Ui,
    label: &'static str,
    _save_label: &'static str,
    get: fn(&Preferences) -> String,
    set: fn(&mut Preferences, &str),
) -> controls::Field {
    ui.preference_fields
        .borrow_mut()
        .insert(label, PreferenceBinding { get, set });
    let read = ui.clone();
    field(
        label,
        move || {
            read.preference_drafts
                .with(|drafts| drafts.get(label).cloned())
                .unwrap_or_else(|| get(&read.prefs.get()))
        },
        move |value| {
            ui.preference_drafts.update(|drafts| {
                drafts.insert(label, value.into());
            });
        },
    )
}

fn changed_preferences(ui: &Ui) -> Vec<(&'static str, String, PreferenceBinding)> {
    let prefs = ui
        .snapshot
        .with(|snapshot| snapshot.as_ref().map(|snapshot| snapshot.prefs.clone()))
        .unwrap_or_else(|| ui.prefs.get());
    let fields = ui.preference_fields.borrow();
    let mut changed = ui.preference_drafts.with(|drafts| {
        drafts
            .iter()
            .filter_map(|(label, value)| {
                fields
                    .get(label)
                    .filter(|binding| (binding.get)(&prefs) != *value)
                    .map(|binding| (*label, value.clone(), *binding))
            })
            .collect::<Vec<_>>()
    });
    changed.sort_by_key(|(label, _, _)| *label);
    changed
}

fn preferences_save_bar(ui: Ui) -> impl IntoElement {
    let visible = ui.clone();
    let labels = ui.clone();
    let save = ui.clone();
    let discard = ui.clone();
    when(
        move || !changed_preferences(&visible).is_empty(),
        move || {
            let labels = labels.clone();
            let save = save.clone();
            let discard = discard.clone();
            surface()
                .child(hint(move || {
                    changed_preferences(&labels)
                        .iter()
                        .map(|(label, _, _)| crate::l10n::tr(label))
                        .collect::<Vec<_>>()
                        .join(" · ")
                }))
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(action("保存设置修改", true, move || {
                            let mut prefs = save.prefs.get();
                            for (_, value, binding) in changed_preferences(&save) {
                                (binding.set)(&mut prefs, &value);
                            }
                            save.save(prefs);
                        }))
                        .child(quiet_action("放弃修改", move || {
                            discard.preference_drafts.set(HashMap::new())
                        })),
                )
        },
    )
}

fn settings_visibility(ui: Ui, keywords: &'static str) -> impl Fn() -> Option<SharedString> {
    let keywords = match keywords {
        "窗口与启动" => {
            "窗口与启动 · 登录系统时启动 · 自动检查并下载更新 · 关闭窗口时 · 窗口样式"
        }
        "这台设备" => "这台设备 · 设备名称 · 外观",
        "隐私与备份" => {
            "隐私与备份 · 排除内容的正则表达式（可留空） · 导出全部本地记录 · 导入备份"
        }
        "数据存储" => "数据存储 · 上传并保存在服务端",
        "设备传输方式" => {
            "设备传输方式 · 默认中继 · 仅直连 · 自动 NAT / 中继保底 · 中继地址（留空使用服务器提供的地址）"
        }
        "Ditto 插件（rutis）" => {
            "Ditto 插件（rutis） · Ditto 监听地址 · Ditto 共享密码 · 远端 Ditto 地址（主机:端口）"
        }
        "桌面快捷键与面板 · 剪贴板与备份设置 · 排除的应用（每行一个）" => {
            "桌面快捷键与面板 · 剪贴板与备份设置 · 排除的应用（每行一个） · 隐私与备份 · 每日自动备份 · 显示面板快捷键 · 顺序复制快捷键 · 暂停记录快捷键 · 悬浮卡片快捷键"
        }
        _ => keywords,
    };
    move || {
        let query = ui.settings_query.get().trim().to_lowercase();
        let translated = keywords
            .split('·')
            .map(|word| crate::l10n::tr(word.trim()))
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        Some(SharedString::from(
            if query.is_empty() || translated.contains(&query) || keywords.contains(&query) {
                "flex flex-col"
            } else {
                "hidden"
            },
        ))
    }
}

fn settings_search(ui: Ui) -> impl IntoElement {
    let read = ui.clone();
    let write = ui.clone();
    let mut navigation = view().flex_row().flex_wrap().gap_1();
    for label in [
        "全部设置",
        "语言 / Language",
        "自动清理历史",
        "账号登录（可选）",
        "桌面快捷键与面板",
        "隐私与备份",
    ] {
        let ui = ui.clone();
        let current = ui.clone();
        navigation = navigation.child(
            quiet_action(label, move || {
                ui.settings_query.set(if label == "全部设置" {
                    String::new()
                } else {
                    crate::l10n::tr(label)
                })
            })
            .bg(move || {
                let query = current.settings_query.get();
                if (label == "全部设置" && query.is_empty()) || query == crate::l10n::tr(label)
                {
                    theme().accent
                } else {
                    theme().background
                }
            }),
        );
    }
    view()
        .gap_2()
        .child(
            field(
                "搜索设置",
                move || read.settings_query.get(),
                move |value| write.settings_query.set(value.into()),
            )
            .hide_label(),
        )
        .child(navigation)
}
fn pref_toggle(
    ui: Ui,
    label: &'static str,
    get: fn(&Preferences) -> bool,
    set: fn(&mut Preferences, bool),
) -> impl IntoElement {
    let read = ui.clone();
    toggle(
        label,
        move || get(&read.prefs.get()),
        move |value| {
            let mut p = ui.prefs.get();
            set(&mut p, value);
            ui.save(p);
        },
    )
}
fn extra_preferences(ui: Ui) -> impl IntoElement {
    let mut panel = surface().child(title("剪贴板与备份设置"))
        .child(pref_toggle(ui.clone(), "后续远端变更写入系统剪贴板", |p|p.apply_remote, |p,v|p.apply_remote=v))
        .child(hint("首次历史同步不写入系统剪贴板。此开关控制后续远端内容变更；安卓受系统限制，仅支持前台手动复制。"))
        .child(pref_text(ui.clone(), "排除的应用（每行一个）", "保存排除的应用", |p|p.excluded_apps.clone(), |p,v|p.excluded_apps=v.into()).multiline(true))
        .child(pref_toggle(ui.clone(), "每日自动备份", |p|p.backup_daily, |p,v|p.backup_daily=v));
    if is_desktop() {
        panel = panel
            .child(title("桌面快捷键与面板"))
            .child(shortcut_preferences(ui.clone()))
            .child(pref_toggle(
                ui.clone(),
                "静默启动",
                |p| p.silent_start,
                |p, v| p.silent_start = v,
            ));
        let mut sizes = nsh_base::radio_group().flex_row().flex_wrap().gap_1();
        for value in 0..=5 {
            let read = ui.clone();
            let write = ui.clone();
            sizes = sizes.child(
                nsh_base::radio()
                    .checked(move || read.prefs.get().panel_size == value)
                    .on_change(move |checked: &bool| {
                        if *checked {
                            let mut prefs = write.prefs.get();
                            prefs.panel_size = value;
                            write.save(prefs);
                        }
                    })
                    .min_h(move || {
                        px(if is_desktop() && window().width.0 >= 850.0 {
                            36.0
                        } else {
                            48.0
                        })
                    })
                    .px_3()
                    .rounded(px(6.0))
                    .bg(move || theme().card)
                    .checked_style(|style| style.bg(theme().accent))
                    .child(text(value.to_string()).text_sm()),
            );
        }
        panel = panel.child(hint("面板大小")).child(sizes);
        let mut positions = nsh_base::radio_group().flex_row().flex_wrap().gap_1();
        for (label, position) in [
            ("居中", "center"),
            ("顶部", "top"),
            ("底部", "bottom"),
            ("左侧", "left"),
            ("右侧", "right"),
            ("托盘附近", "tray"),
        ] {
            let read = ui.clone();
            let write = ui.clone();
            positions = positions.child(
                nsh_base::radio()
                    .checked(move || read.prefs.get().panel_position == position)
                    .on_change(move |_: &bool| {
                        let mut p = write.prefs.get();
                        p.panel_position = position.into();
                        write.save(p);
                    })
                    .min_h(px(48.0))
                    .p_3()
                    .border_1()
                    .border_color(move || theme().border)
                    .checked_style(|s| s.bg(theme().accent).border_color(theme().primary))
                    .child(
                        text(move || crate::l10n::tr(label)).text_color(move || theme().foreground),
                    ),
            );
        }
        panel = panel.child(hint("面板位置")).child(positions)
            .child(hint("托盘附近：使用最近一次托盘点击提供的位置。系统未提供坐标时居中显示；Linux 不提供托盘坐标。"));
        if let Some(reason) = crate::integration::update_unavailable_reason() {
            panel = panel.child(hint(reason));
        } else {
            let check = ui.clone();
            panel = panel
            .child(pref_toggle(ui.clone(), "自动检查并下载更新", |p|p.auto_update, |p,v|p.auto_update=v))
            .child(hint("使用 NSH Updater，默认关闭。开启后每日检查 GitHub 发布清单，校验 SHA256 后替换便携版程序目录，下次启动生效。请勿在程序目录存放个人文件。包管理器安装不使用应用内更新。"))
            .child(action("检查并下载更新", false, move || check.send(Command::CheckUpdate)));
        }
    } else {
        panel = panel
            .child(hint(
                "安卓请前往 GitHub 发布页手动下载安装更新；应用内不会自动替换 APK。",
            ))
            .child(action("打开更新下载页", false, {
                let ui = ui.clone();
                move || {
                    let ui = ui.clone();
                    spawn(async move {
                        if !open_url("https://github.com/ca-x/yank/releases").await {
                            ui.notice.set("无法打开发布页，请检查系统浏览器".into());
                        }
                    });
                }
            }));
    }
    panel.child(form_feedback(ui))
}

fn shortcut_preferences(ui: Ui) -> impl IntoElement {
    let recorder = ui.clone();
    effect(move || {
        let Some(label) = recorder.recording_hotkey.get() else {
            return;
        };
        let cancel = recorder.clone();
        on_key_with(
            "escape",
            KeyOptions {
                when: nsh_core::keymap::When::Always,
                ..Default::default()
            },
            move |_| cancel.recording_hotkey.set(None),
        );
        let keys = (b'a'..=b'z')
            .map(|key| char::from(key).to_string())
            .chain((0..=9).map(|key| key.to_string()))
            .chain((1..=12).map(|key| format!("f{key}")));
        for key in keys {
            for modifiers in [
                "mod",
                "alt",
                "mod+shift",
                "mod+alt",
                "alt+shift",
                "mod+alt+shift",
            ] {
                let shortcut = format!("{modifiers}+{key}");
                if !nsh_core::keymap::Keystroke::parse(&shortcut, os())
                    .is_ok_and(|key| key.reserved(os()).is_none())
                {
                    continue;
                }
                let ui = recorder.clone();
                let value = shortcut.clone();
                on_key_with(
                    &shortcut,
                    KeyOptions {
                        when: nsh_core::keymap::When::Always,
                        ..Default::default()
                    },
                    move |_| {
                        ui.preference_drafts.update(|drafts| {
                            drafts.insert(label, value.clone());
                        });
                        ui.recording_hotkey.set(None);
                    },
                );
            }
        }
    });
    let mut fields = view().gap_3();
    for (label, save_label, get, set) in [
        (
            "显示面板快捷键",
            "保存显示面板快捷键",
            (|p: &Preferences| p.hotkey_show.clone()) as fn(&Preferences) -> String,
            (|p: &mut Preferences, value: &str| p.hotkey_show = value.into())
                as fn(&mut Preferences, &str),
        ),
        (
            "队列下一条快捷键",
            "保存队列下一条快捷键",
            |p: &Preferences| p.hotkey_next.clone(),
            |p: &mut Preferences, value: &str| p.hotkey_next = value.into(),
        ),
        (
            "暂停记录快捷键",
            "保存暂停记录快捷键",
            |p: &Preferences| p.hotkey_pause.clone(),
            |p: &mut Preferences, value: &str| p.hotkey_pause = value.into(),
        ),
        (
            "悬浮卡片快捷键",
            "保存悬浮卡片快捷键",
            |p: &Preferences| p.hotkey_float.clone(),
            |p: &mut Preferences, value: &str| p.hotkey_float = value.into(),
        ),
    ] {
        let _ = save_label;
        ui.preference_fields
            .borrow_mut()
            .insert(label, PreferenceBinding { get, set });
        let read = ui.clone();
        let record = ui.clone();
        let clear = ui.clone();
        fields = fields.child(
            view().gap_1().child(hint(label)).child(
                view()
                    .flex_row()
                    .gap_2()
                    .child(action(
                        move || {
                            if read.recording_hotkey.get() == Some(label) {
                                return crate::l10n::tr("请按组合键，Esc 取消");
                            }
                            let value = read
                                .preference_drafts
                                .with(|drafts| drafts.get(label).cloned())
                                .unwrap_or_else(|| get(&read.prefs.get()));
                            if value.is_empty() {
                                crate::l10n::tr("点击录入快捷键")
                            } else {
                                platform_shortcut(&value)
                            }
                        },
                        false,
                        move || record.recording_hotkey.set(Some(label)),
                    ))
                    .child(quiet_action("清除快捷键", move || {
                        clear.preference_drafts.update(|drafts| {
                            drafts.insert(label, String::new());
                        })
                    })),
            ),
        );
    }
    fields.child(hint("点击快捷键后按下组合键；清除可关闭。修改后统一保存。"))
}

fn recovery_controls(ui: Ui) -> impl IntoElement {
    let pending = ui.clone();
    when(
        move || pending.recovery_pending.get(),
        move || {
            let retry = ui.clone();
            let dismiss = ui.clone();
            let disabled = ui.clone();
            view()
                .gap_2()
                .child(hint(
                    "自动备份尚未恢复：自动采集与备份保持暂停。原备份仍保留。",
                ))
                .child(
                    action("重试恢复自动备份", false, move || {
                        if let Some(path) = retry.recovery_path.get() {
                            retry.send(Command::Import(path));
                        }
                    })
                    .disabled(move || disabled.pending() || disabled.recovery_path.get().is_none()),
                )
                .child(action(
                    "放弃恢复，使用空资料库",
                    false,
                    move || {
                        dismiss
                            .worker
                            .shared
                            .recovery_pending
                            .store(false, Ordering::Relaxed);
                        dismiss.recovery_pending.set(false);
                    },
                ))
        },
    )
}

fn kind_label(kind: &str) -> String {
    crate::l10n::tr(match kind {
        "text" => "文字",
        "link" => "链接",
        "image" => "图片",
        "files" => "文件",
        "code" => "代码",
        "color" => "颜色",
        _ => kind,
    })
}

fn saved_view_label(view: &yank_core::SavedView) -> String {
    let seeded = match view.id.as_str() {
        "default-images" => "图片",
        "default-links" => "链接",
        "default-code" => "代码",
        "default-files" => "文件",
        "default-colors" => "颜色",
        _ => return view.name.clone(),
    };
    if view.name == seeded {
        crate::l10n::tr(seeded)
    } else {
        view.name.clone()
    }
}

fn language_settings(ui: Ui) -> impl IntoElement {
    let mut group = nsh_base::radio_group().flex_row().flex_wrap().gap_1();
    let languages = [("中文", "zh"), ("English", "en")];
    #[cfg(debug_assertions)]
    let languages = languages
        .into_iter()
        .chain([("伪语言（布局测试）", "en-XA")]);
    for (label, language) in languages {
        let read = ui.clone();
        let write = ui.clone();
        group = group.child(
            nsh_base::radio()
                .checked(move || read.prefs.get().language == language)
                .on_change(move |selected: &bool| {
                    if *selected {
                        let mut p = write.prefs.get();
                        p.language = language.into();
                        write.save(p);
                    }
                })
                .min_h(move || {
                    px(if is_desktop() && window().width.0 >= 850.0 {
                        36.0
                    } else {
                        48.0
                    })
                })
                .px_3()
                .py_2()
                .border_1()
                .rounded(move || theme().radius)
                .border_color(move || theme().border)
                .bg(move || theme().card)
                .checked_style(|style| style.bg(theme().accent).border_color(theme().primary))
                .focus_visible(|style| style.outline(px(2.0)).outline_color(theme().ring))
                .child(
                    text(move || crate::l10n::tr(label))
                        .text_sm()
                        .text_color(move || theme().foreground),
                ),
        );
    }
    surface().child(title("语言 / Language")).child(group)
}

fn appearance_choices(ui: Ui) -> impl IntoElement {
    let mut choices = nsh_base::radio_group().flex_row().flex_wrap().gap_1();
    for (label, value) in [("跟随系统", "system"), ("浅色", "light"), ("深色", "dark")] {
        let read = ui.clone();
        let write = ui.clone();
        choices = choices.child(
            nsh_base::radio()
                .checked(move || read.prefs.get().theme == value)
                .on_change(move |checked: &bool| {
                    if *checked {
                        let mut prefs = write.prefs.get();
                        prefs.theme = value.into();
                        write.save(prefs);
                    }
                })
                .min_h(move || {
                    px(if is_desktop() && window().width.0 >= 850.0 {
                        36.0
                    } else {
                        48.0
                    })
                })
                .px_3()
                .rounded(px(6.0))
                .bg(move || theme().card)
                .checked_style(|style| style.bg(theme().accent))
                .child(text(crate::l10n::label(label)).text_sm()),
        );
    }
    choices
}

fn smart_range_choices(ui: Ui) -> impl IntoElement {
    let mut choices = nsh_base::radio_group().flex_row().flex_wrap().gap_1();
    for (label, value) in [
        ("不限", 0),
        ("最近一周", 7),
        ("最近一月", 30),
        ("最近一年", 365),
    ] {
        let ui = ui.clone();
        choices = choices.child(
            nsh_base::radio()
                .checked(move || ui.smart_days.get() == value)
                .on_change(move |checked: &bool| {
                    if *checked {
                        ui.smart_days.set(value);
                    }
                })
                .min_h(move || {
                    px(if is_desktop() && window().width.0 >= 850.0 {
                        36.0
                    } else {
                        48.0
                    })
                })
                .px_3()
                .rounded(px(6.0))
                .bg(move || theme().card)
                .checked_style(|style| style.bg(theme().accent))
                .child(text(crate::l10n::label(label)).text_sm()),
        );
    }
    choices
}

#[derive(Clone, Debug, PartialEq)]
struct CleanupDraft {
    enabled: bool,
    mode: yank_core::CleanupMode,
    max_items: String,
    per_type: std::collections::BTreeMap<String, String>,
    days: String,
}
impl CleanupDraft {
    fn from_prefs(p: &Preferences) -> Self {
        Self {
            enabled: p.cleanup.enabled,
            mode: p.cleanup.mode,
            max_items: p.cleanup.max_items.to_string(),
            per_type: p
                .cleanup
                .per_type
                .iter()
                .map(|(k, v)| (k.clone(), v.to_string()))
                .collect(),
            days: p.retention_days.to_string(),
        }
    }
    fn parse(&self) -> Result<(yank_core::CleanupPolicy, u32), ()> {
        fn count(value: &str) -> Result<u32, ()> {
            let n = value.parse::<u32>().map_err(|_| ())?;
            if (1..=1_000_000).contains(&n) {
                Ok(n)
            } else {
                Err(())
            }
        }
        let policy = yank_core::CleanupPolicy {
            enabled: self.enabled,
            mode: self.mode,
            max_items: count(&self.max_items)?,
            per_type: self
                .per_type
                .iter()
                .map(|(kind, value)| Ok((kind.clone(), count(value)?)))
                .collect::<Result<_, ()>>()?,
        };
        policy.validate().map_err(|_| ())?;
        Ok((policy, self.days.parse::<u32>().map_err(|_| ())?))
    }
}
fn cleanup_reduces(old: &Preferences, policy: &yank_core::CleanupPolicy, days: u32) -> bool {
    policy.enabled
        && (!old.cleanup.enabled
            || old.cleanup.mode != policy.mode
            || policy.max_items < old.cleanup.max_items
            || policy.per_type.iter().any(|(kind, n)| {
                old.cleanup
                    .per_type
                    .get(kind)
                    .is_none_or(|previous| n < previous)
            })
            || (days > 0 && (old.retention_days == 0 || days < old.retention_days)))
}
fn cleanup_settings(ui: Ui) -> impl IntoElement {
    let draft = ui.cleanup_draft;
    let edited = ui.cleanup_edited;
    let sync = ui.clone();
    effect(move || {
        let prefs = sync.prefs.get();
        if !edited.get() {
            draft.set(CleanupDraft::from_prefs(&prefs));
        }
    });
    let mut panel = surface()
        .child(title("自动清理历史"))
        .child(hint("仅清理未收藏的有效记录，收藏始终保留。保存后生效。"))
        .child(toggle(
            "启用自动清理",
            move || draft.get().enabled,
            move |enabled| {
                edited.set(true);
                draft.update(|d| d.enabled = enabled);
            },
        ));
    let mut modes = nsh_base::radio_group().flex_row().flex_wrap().gap_1();
    for (label, mode) in [
        ("按总数保留", yank_core::CleanupMode::Total),
        ("按类型分别保留", yank_core::CleanupMode::PerType),
    ] {
        modes = modes.child(
            nsh_base::radio()
                .checked(move || draft.get().mode == mode)
                .on_change(move |selected: &bool| {
                    if *selected {
                        edited.set(true);
                        draft.update(|d| d.mode = mode);
                    }
                })
                .min_h(move || {
                    px(if is_desktop() && window().width.0 >= 850.0 {
                        36.0
                    } else {
                        48.0
                    })
                })
                .px_3()
                .py_2()
                .border_1()
                .rounded(move || theme().radius)
                .border_color(move || theme().border)
                .bg(move || theme().card)
                .checked_style(|style| style.bg(theme().accent).border_color(theme().primary))
                .focus_visible(|style| style.outline(px(2.0)).outline_color(theme().ring))
                .child(
                    text(move || crate::l10n::tr(label))
                        .text_sm()
                        .text_color(move || theme().foreground),
                ),
        );
    }
    panel = panel.child(modes).child(when(
        move || draft.get().mode == yank_core::CleanupMode::Total,
        move || {
            field(
                "保留最新的未收藏记录总数",
                move || draft.get().max_items,
                move |value| {
                    edited.set(true);
                    draft.update(|d| d.max_items = value.into());
                },
            )
        },
    ));
    panel = panel.child(when(
        move || draft.get().mode == yank_core::CleanupMode::PerType,
        move || {
            let mut fields = view().gap_3();
            for (kind, label) in [
                ("text", "文字保留条数"),
                ("link", "链接保留条数"),
                ("image", "图片保留条数"),
                ("files", "文件保留条数"),
                ("code", "代码保留条数"),
                ("color", "颜色保留条数"),
            ] {
                fields = fields.child(field(
                    label,
                    move || draft.get().per_type.get(kind).cloned().unwrap_or_default(),
                    move |value| {
                        edited.set(true);
                        draft.update(|d| {
                            d.per_type.insert(kind.into(), value.into());
                        });
                    },
                ));
            }
            fields.child(hint("每类保留最新的未收藏记录；其他类型不按数量清理。"))
        },
    ));
    let save = ui.clone();
    panel.child(field("同时清理超过天数的记录（0 为不按时间清理）", move || draft.get().days, move |value| { edited.set(true); draft.update(|d|d.days=value.into()); }))
        .child(hint("条数请输入 1 至 1,000,000 的整数；天数请输入非负整数。关闭自动清理时，天数也不生效。"))
        .child(hint("清理删除会同步到已配对设备；启用服务器存储时也会同步到服务器。策略仅保存在本机，不会同步；不同设备的限制可能导致更多记录被清理。"))
        .child(action("保存清理设置", true, move || {
            let Ok((policy, days)) = draft.get().parse() else { save.notice.set("清理设置无效：条数须为 1 至 1,000,000 的整数，天数须为非负整数。".into()); return; };
            let old = save.prefs.get();
            let commit = save.clone();
            let apply = move || { let mut current = commit.prefs.get();
                if current.cleanup != old.cleanup || current.retention_days != old.retention_days { commit.notice.set("清理设置已变化，请重新检查后保存。".into()); return; }
                current.cleanup=policy.clone(); current.retention_days=days; commit.save(current); edited.set(false);
            };
            if cleanup_reduces(&save.prefs.get(), &draft.get().parse().unwrap().0, days) {
                let answer = alert_dialog().title(crate::l10n::tr("应用清理限制？"))
                    .description(crate::l10n::tr("启用或降低限制后，超出限制的未收藏记录将被清理。删除会同步到已配对设备及已启用的服务器存储。收藏不受影响。"))
                    .cancel("cancel",crate::l10n::tr("取消")).destructive("apply",crate::l10n::tr("应用清理设置")).show();
                spawn(async move { if answer.await.is_ok_and(|a|a.action.as_deref()==Some("apply")) { apply(); } });
            } else { apply(); }
        }).disabled(move || ui.pending() || !edited.get()))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct RevisionHarness {
        worker: std::sync::Mutex<Option<Worker>>,
    }

    #[component]
    fn RevisionControls() -> impl IntoElement {
        let harness = nsh_core::element::engine_context::<RevisionHarness>().unwrap();
        let ui = Ui::new(Rc::new(harness.worker.lock().unwrap().take().unwrap()));
        let login = ui.clone();
        let guest = ui.clone();
        let logout = ui.clone();
        let unpair = ui.clone();
        let pair = ui.clone();
        view()
            .child(action("login", false, move || {
                login.send(Command::Login(
                    "http://localhost".into(),
                    "user".into(),
                    "password".into(),
                    0,
                ))
            }))
            .child(action("guest", false, move || {
                let mut p = guest.prefs.get();
                p.detach_account();
                guest.save(p);
            }))
            .child(action("logout", false, move || {
                logout.send(Command::Logout)
            }))
            .child(action("save", false, move || {
                ui.send(Command::Save(ui.prefs.get(), 0))
            }))
            .child(action("unpair", false, move || {
                unpair.send(Command::Unpair("paired-device".into()))
            }))
            .child(action("pair", false, move || {
                pair.send(Command::PairCode("DEVICE".into(), false, 0))
            }))
    }

    #[component]
    fn QuickPasteControls() -> impl IntoElement {
        let harness = nsh_core::element::engine_context::<RevisionHarness>().unwrap();
        let ui = Ui::new(Rc::new(harness.worker.lock().unwrap().take().unwrap()));
        let clips = (1..=12)
            .map(|index| {
                let mut clip = Clip::text("test", &format!("Record {index}"));
                clip.id = format!("record-{index}");
                clip
            })
            .collect::<Vec<_>>();
        ui.snapshot.set(Some(Snapshot {
            feedback: None,
            network_status: String::new(),
            identity: None,
            discovered: Vec::new(),
            servers: Vec::new(),
            clips,
            stats: Default::default(),
            prefs: Preferences::default(),
            peers: Vec::new(),
            conflicts: Vec::new(),
            query: String::new(),
            filter: "all".into(),
            error: String::new(),
            has_more: false,
            has_earlier: false,
            views: Vec::new(),
            boards: Vec::new(),
            selected: None,
        }));
        let page = ui.clone();
        let content = ui.clone();
        view()
            .flex_1()
            .min_h_0()
            .child(text(move || format!("Page: {}", page.page.get())))
            .child(dynamic(move || {
                if content.page.get() == "detail" {
                    details(content.clone()).into_element()
                } else {
                    history(content.clone(), computed(|| false)).into_element()
                }
            }))
            .child(field("测试详情编辑器", || "draft".to_owned(), |_| {}).multiline(true))
            .child(action("列表外详情", false, move || {
                ui.snapshot.update(|snapshot| {
                    let snapshot = snapshot.as_mut().unwrap();
                    snapshot.selected = snapshot.clips.first().cloned();
                    snapshot.clips.clear();
                });
                ui.selected.set("record-1".into());
                ui.page.set("detail".into());
            }))
    }

    fn quick_paste_app(
        os: nsh_core::platform::Os,
    ) -> (
        nsh_testing::Headless,
        std::sync::mpsc::Receiver<Command>,
        tempfile::TempDir,
    ) {
        use std::sync::{Mutex, mpsc};
        let directory = tempfile::tempdir().unwrap();
        let running = Worker::start(directory.path().into(), false).unwrap();
        let shared = running.shared.clone();
        shared.stop.store(true, Ordering::Relaxed);
        drop(running);
        let (commands, received) = mpsc::channel();
        let (_snapshots, snapshots) = mpsc::channel();
        let harness = RevisionHarness {
            worker: Mutex::new(Some(Worker {
                commands,
                snapshots,
                shared,
            })),
        };
        let mut config =
            nsh_engine::EngineConfig::new(nsh_engine::Root::of::<QuickPasteControls>());
        config.context = config.context.with(harness);
        config.environment.os = os;
        config.environment.idiom = nsh_core::platform::Idiom::Desktop;
        let mut app = nsh_testing::Headless::start(config).unwrap();
        app.first_render().unwrap();
        // Headless does not apply native AutoFocus. Explicitly put focus in
        // search so these tests exercise editing-aware key dispatch.
        app.type_text("搜索文字、标题或收藏板", "").unwrap();
        for command in received.try_iter() {
            assert!(matches!(command, Command::Search(..)));
        }
        (app, received, directory)
    }

    #[test]
    fn search_arrows_stay_in_history_and_enter_pastes_without_detail_hydration()
    -> Result<(), String> {
        let (mut app, commands, _directory) = quick_paste_app(nsh_core::platform::Os::Linux);
        app.press_key("arrowdown")?;
        assert!(matches!(commands.try_recv().unwrap(), Command::Select(id) if id == "record-1"));
        app.press_key("arrowdown")?;
        assert!(matches!(commands.try_recv().unwrap(), Command::Select(id) if id == "record-2"));
        assert!(
            app.shows("Page: history"),
            "keyboard selection must not open detail on narrow windows"
        );
        app.press_key("enter")?;
        assert!(
            matches!(commands.try_recv().unwrap(), Command::Paste(id, WriteFormat::Original) if id == "record-2")
        );
        assert!(
            commands.try_recv().is_err(),
            "one Enter must send one paste"
        );
        Ok(())
    }

    #[test]
    fn first_ten_shortcuts_use_the_platform_modifier_even_in_search() -> Result<(), String> {
        for os in [
            nsh_core::platform::Os::Linux,
            nsh_core::platform::Os::MacOs,
            nsh_core::platform::Os::Windows,
        ] {
            let (mut app, commands, _directory) = quick_paste_app(os);
            app.press_key("mod+0")?;
            assert!(
                matches!(commands.try_recv().unwrap(), Command::Paste(id, WriteFormat::Original) if id == "record-10")
            );
            assert!(commands.try_recv().is_err());
        }
        Ok(())
    }

    #[test]
    fn saved_detail_can_paste_after_it_leaves_the_current_result_set() -> Result<(), String> {
        let (mut app, commands, _directory) = quick_paste_app(nsh_core::platform::Os::Linux);
        app.press("列表外详情")?;
        app.wait_for("粘贴到原应用")?;
        app.press("粘贴到原应用")?;
        assert!(
            matches!(commands.try_recv().unwrap(), Command::Paste(id, WriteFormat::Original) if id == "record-1")
        );
        assert!(commands.try_recv().is_err());
        Ok(())
    }

    #[test]
    fn detail_menu_pastes_the_saved_text_without_formatting() -> Result<(), String> {
        let (mut app, commands, _directory) = quick_paste_app(nsh_core::platform::Os::Linux);
        app.press("列表外详情")?;
        app.press("更多")?;
        app.press("粘贴为纯文本（Shift+Enter）")?;
        assert!(
            matches!(commands.try_recv(), Ok(Command::Paste(id, WriteFormat::PlainText)) if id == "record-1")
        );
        Ok(())
    }

    #[test]
    fn enter_on_a_toolbar_button_activates_it_instead_of_pasting() -> Result<(), String> {
        let (mut app, commands, _directory) = quick_paste_app(nsh_core::platform::Os::MacOs);
        app.press_key("tab")?;
        app.press_key("enter")?;
        assert!(
            commands.try_recv().is_err(),
            "Enter on the already checked type filter must not paste"
        );
        assert!(commands.try_recv().is_err());
        assert!(app.shows("Page: history"));
        Ok(())
    }

    #[test]
    fn enter_on_a_history_row_pastes_the_focused_record() -> Result<(), String> {
        let (mut app, commands, _directory) = quick_paste_app(nsh_core::platform::Os::MacOs);
        let mut reached = false;
        for _ in 0..24 {
            app.press_key("tab")?;
            if commands
                .try_iter()
                .any(|command| matches!(command, Command::Select(id) if id=="record-2"))
            {
                reached = true;
                break;
            }
        }
        assert!(reached, "keyboard can reach the second history row");
        app.press_key("arrowdown")?;
        assert!(matches!(commands.try_recv().unwrap(), Command::Select(id) if id == "record-3"));
        app.press_key("enter")?;
        let command = commands.try_recv().unwrap();
        assert!(
            matches!(&command, Command::Paste(id, WriteFormat::Original) if id == "record-3"),
            "selected record after arrow navigation: {command:?}"
        );
        assert!(commands.try_recv().is_err());
        Ok(())
    }

    #[test]
    fn shift_enter_pastes_plain_text_from_search_without_waiting_for_details() -> Result<(), String>
    {
        let (mut app, commands, _directory) = quick_paste_app(nsh_core::platform::Os::MacOs);
        app.press_key("shift+enter")?;
        assert!(
            matches!(commands.try_recv(), Ok(Command::Paste(id, WriteFormat::PlainText)) if id == "record-1")
        );
        assert!(
            commands.try_recv().is_err(),
            "one shortcut must produce only one paste"
        );
        Ok(())
    }

    #[test]
    fn detail_editor_keeps_its_arrow_keys_enter_and_number_shortcuts() -> Result<(), String> {
        let (mut app, commands, _directory) = quick_paste_app(nsh_core::platform::Os::Linux);
        app.type_text("测试详情编辑器", "draft")?;
        app.press_key("arrowdown")?;
        app.press_key("mod+1")?;
        app.press_key("enter")?;
        app.press_key("shift+enter")?;
        assert!(
            commands.try_recv().is_err(),
            "editing a draft must not select or paste history"
        );
        Ok(())
    }

    #[test]
    fn enter_during_pending_search_cannot_paste_previous_results() -> Result<(), String> {
        let (mut app, commands, _directory) = quick_paste_app(nsh_core::platform::Os::Linux);
        app.type_text("搜索文字、标题或收藏板", "new query")?;
        while let Ok(command) = commands.try_recv() {
            assert!(matches!(command, Command::Search(..)));
        }
        app.press_key("enter")?;
        app.press_key("shift+enter")?;
        assert!(
            commands.try_recv().is_err(),
            "pending search must not paste a stale row"
        );
        Ok(())
    }

    #[test]
    fn queued_commands_preserve_auth_revisions_and_revoke_before_worker_runs() -> Result<(), String>
    {
        use std::sync::{Mutex, mpsc};
        let directory = tempfile::tempdir().map_err(|e| e.to_string())?;
        let running = Worker::start(directory.path().into(), false).map_err(|e| e.to_string())?;
        let shared = running.shared.clone();
        shared.stop.store(true, Ordering::Relaxed);
        drop(running);
        let (commands, received) = mpsc::channel();
        let (_snapshots, snapshots) = mpsc::channel();
        let harness = RevisionHarness {
            worker: Mutex::new(Some(Worker {
                commands,
                snapshots,
                shared: shared.clone(),
            })),
        };
        let mut config = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<RevisionControls>());
        config.context = config.context.with(harness);
        let mut app = nsh_testing::Headless::start(config).map_err(|e| e.to_string())?;
        app.wait_for("save")?;
        app.press("save")?;
        assert!(matches!(received.try_recv().unwrap(), Command::Save(_, 0)));
        app.press("login")?;
        assert!(matches!(
            received.try_recv().unwrap(),
            Command::Login(_, _, _, 1)
        ));
        app.press("login")?;
        assert_eq!(
            shared.auth_revision.load(Ordering::SeqCst),
            1,
            "a blocked duplicate must not cancel the first login"
        );
        assert!(received.try_recv().is_err());
        app.press("guest")?;
        assert_eq!(shared.auth_revision.load(Ordering::SeqCst), 2);
        assert!(
            matches!(received.try_recv().unwrap(), Command::Save(_, 2)),
            "save uses the revision assigned while revoking the pending login"
        );
        assert!(shared.prefs.lock().unwrap().token.is_empty());
        app.press("logout")?;
        assert_eq!(shared.auth_revision.load(Ordering::SeqCst), 3);
        assert!(matches!(received.try_recv().unwrap(), Command::Logout));
        app.press("pair")?;
        assert!(matches!(
            received.try_recv().unwrap(),
            Command::PairCode(_, false, 0)
        ));
        app.press("unpair")?;
        assert!(
            shared
                .peer_access
                .lock()
                .unwrap()
                .contains_key("paired-device"),
            "unpair must revoke immediately while the worker has not processed the queue"
        );
        assert!(matches!(
            received.try_recv().unwrap(),
            Command::Unpair(id) if id == "paired-device"
        ));
        assert_eq!(shared.pair_epoch.load(Ordering::SeqCst), 1);
        app.press("pair")?;
        assert!(
            matches!(received.try_recv().unwrap(), Command::PairCode(_, false, 1)),
            "a new pairing intent must use the epoch after unpair"
        );
        Ok(())
    }

    #[test]
    fn queued_preferences_revoke_upload_and_account_without_enabling_permissions() {
        let mut shared = Preferences {
            upload: true,
            token: "session".into(),
            account_id: "account".into(),
            ..Default::default()
        };
        let mut proposed = shared.clone();
        proposed.upload = false;
        reduce_permissions(&mut shared, &proposed);
        assert!(!shared.upload);
        assert_eq!(shared.token, "session");
        proposed.upload = true;
        reduce_permissions(&mut shared, &proposed);
        assert!(
            !shared.upload,
            "an unvalidated save must never grant upload"
        );
        proposed.detach_account();
        reduce_permissions(&mut shared, &proposed);
        assert!(shared.token.is_empty());
        assert!(shared.account_id.is_empty());
        assert!(!shared.upload);
    }

    #[test]
    fn text_fallback_does_not_make_native_binary_formats_editable() {
        let mut clip = Clip::text("test", "fallback");
        assert!(text_editable(&clip));
        clip.formats.push(ClipFormat {
            format: "native-binary".into(),
            mime: None,
            data: vec![0, 255, 1],
        });
        assert!(!text_editable(&clip));
    }
}
