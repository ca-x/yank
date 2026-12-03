//! Searchable preference sections and their native controls.
use super::{
    Command, Ui, appearance_choices, cleanup_settings,
    controls::{action, field, hint, page_column, quiet_action, surface, title, toggle},
    desktop_settings, form_feedback, history_settings, language_settings, pref_text, pref_toggle,
    preferences_save_bar, recovery_controls, shortcuts, text,
};
use nsh_base::{alert_dialog, theme};
use nsh_core::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Section {
    #[default]
    General,
    History,
    Desktop,
    Sync,
    Privacy,
}

impl Section {
    const ALL: [Self; 5] = [
        Self::General,
        Self::History,
        Self::Desktop,
        Self::Sync,
        Self::Privacy,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::General => "通用",
            Self::History => "历史与剪贴板",
            Self::Desktop => "桌面快捷键与面板",
            Self::Sync => "账号与同步",
            Self::Privacy => "隐私与备份",
        }
    }
}

struct Card {
    section: Section,
    terms: &'static [&'static str],
    build: fn(Ui) -> AnyElement,
    desktop_only: bool,
}

impl Card {
    const fn new(
        section: Section,
        terms: &'static [&'static str],
        build: fn(Ui) -> AnyElement,
    ) -> Self {
        Self {
            section,
            terms,
            build,
            desktop_only: false,
        }
    }

    const fn desktop(mut self) -> Self {
        self.desktop_only = true;
        self
    }

    fn visible(&self, ui: &Ui) -> bool {
        if self.desktop_only && !is_desktop() {
            return false;
        }
        let query = ui.settings_query.with(|query| query.trim().to_lowercase());
        if query.is_empty() {
            return ui.settings_section.get() == self.section;
        }
        let terms = self
            .terms
            .iter()
            .chain([self.section.label()].iter())
            .flat_map(|term| [term.to_lowercase(), crate::l10n::tr(term).to_lowercase()])
            .collect::<Vec<_>>()
            .join(" ");
        query.split_whitespace().all(|word| terms.contains(word))
    }
}

const CARDS: &[Card] = &[
    Card::new(Section::General, &["语言 / Language"], |ui| {
        language_settings(ui).into_element()
    }),
    Card::new(
        Section::General,
        &["这台设备", "设备名称", "外观"],
        |ui| device(ui).into_element(),
    ),
    Card::new(
        Section::General,
        &[
            "窗口与启动",
            "静默启动",
            "登录系统时启动",
            "关闭窗口时",
            "窗口样式",
        ],
        |ui| desktop_settings(ui).into_element(),
    )
    .desktop(),
    Card::new(
        Section::General,
        &["软件更新", "自动检查并下载更新"],
        |ui| updates(ui).into_element(),
    ),
    Card::new(
        Section::History,
        &["历史显示范围", "不限日期"],
        |ui| history_settings(ui).into_element(),
    ),
    Card::new(
        Section::History,
        &["自动清理历史", "启用自动清理", "保留最新的未收藏记录总数"],
        |ui| cleanup_settings(ui).into_element(),
    ),
    Card::new(
        Section::Desktop,
        &[
            "全局快捷键",
            "显示面板快捷键",
            "队列下一条快捷键",
            "暂停记录快捷键",
            "悬浮卡片快捷键",
        ],
        |ui| shortcuts::preferences(ui).into_element(),
    )
    .desktop(),
    Card::new(
        Section::Desktop,
        &[
            "剪贴板面板",
            "面板宽度（pt）",
            "面板大小",
            "面板位置",
            "光标处",
            "鼠标指针",
            "托盘附近",
        ],
        |ui| panel(ui).into_element(),
    )
    .desktop(),
    Card::new(
        Section::Sync,
        &["账号登录（可选）", "服务器", "用户名", "密码"],
        |ui| account(ui).into_element(),
    ),
    Card::new(
        Section::Sync,
        &[
            "数据存储",
            "上传并保存在服务端",
            "后续远端变更写入系统剪贴板",
        ],
        |ui| storage(ui).into_element(),
    ),
    Card::new(
        Section::Sync,
        &[
            "设备传输方式",
            "默认中继",
            "仅直连",
            "自动 NAT / 中继保底",
            "中继地址（留空使用服务器提供的地址）",
        ],
        |ui| transport(ui).into_element(),
    ),
    Card::new(
        Section::Sync,
        &[
            "Ditto 插件（rutis）",
            "Ditto 监听地址",
            "Ditto 共享密码",
            "远端 Ditto 地址（主机:端口）",
        ],
        |ui| ditto(ui).into_element(),
    ),
    Card::new(
        Section::Privacy,
        &[
            "排除的应用（每行一个）",
            "排除内容的正则表达式（可留空）",
            "每日自动备份",
            "导出全部本地记录",
            "导入备份",
        ],
        |ui| privacy(ui).into_element(),
    ),
];

pub(super) fn page(ui: Ui) -> impl IntoElement {
    let scroll_ref = element_ref();
    let section = ui.settings_section;
    let query = ui.settings_query;
    let recording = ui.recording_hotkey;
    let mut navigation = view().flex_row().flex_wrap().gap_1();
    for item in Section::ALL {
        if item == Section::Desktop && !is_desktop() {
            continue;
        }
        let selected = move || query.with(|query| query.trim().is_empty()) && section.get() == item;
        navigation = navigation.child(
            quiet_action(item.label(), move || {
                recording.set(None);
                query.set(String::new());
                section.set(item);
                scroll_ref.scroll_to_offset(px(0.0), false);
            })
            .selected(selected)
            .bg(move || {
                if selected() {
                    theme().accent
                } else {
                    theme().background
                }
            }),
        );
    }
    let no_results = ui.clone();
    let mut content = page_column().child(when(
        move || !CARDS.iter().any(|card| card.visible(&no_results)),
        || surface().child(hint("没有匹配的设置")),
    ));
    for card in CARDS {
        let read = ui.clone();
        let build = ui.clone();
        content = content.child(when(
            move || card.visible(&read),
            move || (card.build)(build.clone()),
        ));
    }
    view()
        .flex_1()
        .min_h_0()
        .child(
            view()
                .px_4()
                .py_2()
                .border_b_1()
                .border_color(move || theme().border)
                .child(
                    page_column().gap_2().child(navigation).child(
                        field(
                            "搜索设置",
                            move || query.get(),
                            move |value| {
                                recording.set(None);
                                query.set(value.into());
                                scroll_ref.scroll_to_offset(px(0.0), false);
                            },
                        )
                        .hide_label(),
                    ),
                ),
        )
        .child(
            scroll()
                .element_ref(&scroll_ref)
                .test_id("settings-scroll")
                .flex_1()
                .min_h_0()
                .p_4()
                .child(content),
        )
        .child(preferences_save_bar(ui))
}

fn device(ui: Ui) -> impl IntoElement {
    surface()
        .child(title("这台设备"))
        .child(pref_text(
            ui.clone(),
            "设备名称",
            "保存设备名称",
            |p| p.device_name.clone(),
            |p, value| p.device_name = value.into(),
        ))
        .child(appearance_choices(ui))
}

fn panel(ui: Ui) -> impl IntoElement {
    let mut sizes = nsh_base::radio_group()
        .accessibility_label(move || Some(crate::l10n::tr("面板宽度（pt）").into()))
        .flex_row()
        .flex_wrap()
        .gap_1();
    for value in 0..=5 {
        let read = ui.clone();
        let write = ui.clone();
        sizes = sizes.child(
            panel_choice()
                .checked(move || read.prefs.get().panel_size == value)
                .on_change(move |&checked: &bool| {
                    if checked {
                        let mut prefs = write.prefs.get();
                        prefs.panel_size = value;
                        write.save(prefs);
                    }
                })
                .child(text(super::desktop::panel_width(value).to_string()).text_sm()),
        );
    }
    let mut positions = nsh_base::radio_group()
        .accessibility_label(move || Some(crate::l10n::tr("面板位置").into()))
        .flex_row()
        .flex_wrap()
        .gap_1();
    for (label, position) in [
        ("光标处", "cursor"),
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
            panel_choice()
                .checked(move || read.prefs.get().panel_position == position)
                .on_change(move |&checked: &bool| {
                    if checked {
                        let mut prefs = write.prefs.get();
                        prefs.panel_position = position.into();
                        write.save(prefs);
                    }
                })
                .child(text(crate::l10n::label(label)).text_sm()),
        );
    }
    surface()
        .gap_2()
        .child(title("剪贴板面板"))
        .child(hint("面板位置"))
        .child(positions)
        .child(when(
            move || matches!(ui.prefs.get().panel_position.as_str(), "cursor" | "tray"),
            move || {
                hint(move || {
                    crate::l10n::tr(if os() == nsh_core::platform::Os::Linux {
                        "Linux 的窗口位置由桌面环境决定。"
                    } else if ui.prefs.get().panel_position == "cursor" {
                        "打开时跟随鼠标指针。无法获取位置时居中显示。"
                    } else {
                        "使用最近一次托盘点击的位置。无法获取位置时居中显示。"
                    })
                })
            },
        ))
        .child(hint("面板宽度（pt）"))
        .child(sizes)
}

fn panel_choice() -> nsh_base::RadioElement {
    nsh_base::radio()
        .min_h(move || {
            px(if window().width.0 >= 850.0 {
                36.0
            } else {
                48.0
            })
        })
        .px_3()
        .items_center()
        .justify_center()
        .border_1()
        .rounded(move || theme().radius)
        .border_color(move || theme().border)
        .bg(move || theme().card)
        .checked_style(|style| style.bg(theme().accent).border_color(theme().primary))
        .hover(|style| style.bg(theme().muted))
        .focus_visible(|style| style.outline(px(2.0)).outline_color(theme().ring))
}

fn updates(ui: Ui) -> impl IntoElement {
    let card = surface().child(title("软件更新"));
    if !is_desktop() {
        return card
            .child(hint(
                "安卓请前往 GitHub 发布页手动下载安装更新；应用内不会自动替换 APK。",
            ))
            .child(
                action("打开更新下载页", false, move || {
                    let notice = ui.notice;
                    spawn(async move {
                        if !open_url("https://github.com/ca-x/yank/releases").await {
                            notice.set("无法打开发布页，请检查系统浏览器".into());
                        }
                    });
                })
                .self_start(),
            );
    }
    if let Some(reason) = crate::integration::update_unavailable_reason() {
        return card.child(hint(reason));
    }
    card.child(pref_toggle(
        ui.clone(),
        "自动检查并下载更新",
        |p| p.auto_update,
        |p, v| p.auto_update = v,
    ))
    .child(hint(
        "每天检查 GitHub。下载并校验后，下次启动生效。程序目录请勿存放个人文件。",
    ))
    .child(
        action("检查并下载更新", false, move || {
            ui.send(Command::CheckUpdate)
        })
        .self_start(),
    )
}

fn account(ui: Ui) -> impl IntoElement {
    let (server, username, password) = (ui.server, ui.username, ui.password);
    let login = ui.clone();
    let pending = ui.clone();
    let guest = ui.clone();
    let status = ui.prefs;
    surface()
        .child(title("账号登录（可选）"))
        .child(hint(
            "本地记录无需登录。登录后可发现同账号设备，并选择是否上传。",
        ))
        .child(field(
            "服务器地址，例如 https://yank.example.com",
            move || server.get(),
            move |s| server.set(s.into()),
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(view().flex_1().min_w(px(160.0)).child(field(
                    "用户名",
                    move || username.get(),
                    move |s| username.set(s.into()),
                )))
                .child(
                    view().flex_1().min_w(px(160.0)).child(
                        field(
                            "密码",
                            move || password.get(),
                            move |s| password.set(s.into()),
                        )
                        .masked(true),
                    ),
                ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    action("登录并关联此设备", true, move || {
                        login.send(Command::Login(
                            server.get(),
                            username.get(),
                            password.get(),
                            0,
                        ))
                    })
                    .disabled(move || pending.pending()),
                )
                .child(quiet_action(
                    "仅使用发现与中继，不关联账号",
                    move || {
                        let mut p = guest.prefs.get();
                        p.detach_account();
                        p.server_url = server.get();
                        guest.save(p);
                    },
                )),
        )
        .child(when(move || status.with(|p| !p.token.is_empty()), {
            let ui = ui.clone();
            move || {
                let ui = ui.clone();
                quiet_action("退出账号，继续离线使用", move || {
                    ui.send(Command::Logout)
                })
                .self_start()
            }
        }))
        .child(form_feedback(ui))
}

fn storage(ui: Ui) -> impl IntoElement {
    let read = ui.clone();
    let change = ui.clone();
    surface()
        .child(title("数据存储"))
        .child(toggle("上传并保存在服务端", move || read.prefs.get().upload, move |enabled| {
            if enabled {
                if change.prefs.get().token.is_empty() {
                    change.notice.set("请先登录账号；本地历史仍可正常使用。".into());
                    return;
                }
                let ui = change.clone();
                let answer = alert_dialog()
                    .title(crate::l10n::tr("启用服务器存储？"))
                    .description(crate::l10n::tr("本机历史及后续修改将上传到当前账号的服务器存储。设备中继不需要此选项。关闭后，已上传内容仍保留在服务器。"))
                    .cancel("cancel", crate::l10n::tr("取消"))
                    .action("enable", crate::l10n::tr("启用存储"))
                    .show();
                spawn(async move {
                    if answer.await.is_ok_and(|a| a.action.as_deref() == Some("enable")) {
                        let mut p = ui.prefs.get();
                        p.upload = true;
                        ui.save(p);
                    }
                });
            } else {
                let mut p = change.prefs.get();
                p.upload = false;
                change.save(p);
            }
        }))
        .child(hint("默认关闭。关闭后不再上传新数据，已发出的请求可能完成；已有远端数据请在管理页删除。"))
        .child(pref_toggle(ui, "后续远端变更写入系统剪贴板", |p| p.apply_remote, |p, value| p.apply_remote = value))
        .child(hint("首次历史同步不写入系统剪贴板。此开关控制后续远端内容变更；安卓受系统限制，仅支持前台手动复制。"))
}

fn transport(ui: Ui) -> impl IntoElement {
    let mut choices = nsh_base::radio_group()
        .accessibility_label(move || Some(crate::l10n::tr("设备传输方式").into()))
        .flex_row()
        .flex_wrap()
        .gap_1();
    for (label, mode) in [
        ("默认中继", "relay"),
        ("仅直连", "direct"),
        ("自动 NAT / 中继保底", "auto"),
    ] {
        let read = ui.clone();
        let write = ui.clone();
        choices = choices.child(
            panel_choice()
                .checked(move || read.prefs.get().mode == mode)
                .on_change(move |&checked: &bool| {
                    if checked {
                        let mut p = write.prefs.get();
                        p.mode = mode.into();
                        write.save(p);
                    }
                })
                .child(text(crate::l10n::label(label)).text_sm()),
        );
    }
    surface()
        .child(title("设备传输方式"))
        .child(choices)
        .child(hint(
            "仅直连不经过中继；自动模式尝试 NAT 穿透并保留中继回退。实际链路状态显示在窗口底部。",
        ))
        .child(pref_text(
            ui,
            "中继地址（留空使用服务器提供的地址）",
            "保存中继地址",
            |p| p.relay_url.clone(),
            |p, v| p.relay_url = v.into(),
        ))
}

fn ditto(ui: Ui) -> impl IntoElement {
    surface()
        .child(title("Ditto 插件（rutis）"))
        .child(pref_toggle(ui.clone(), "接收 Ditto 推送", |p| p.ditto_enabled, |p, enabled| p.ditto_enabled = enabled))
        .child(pref_text(ui.clone(), "Ditto 监听地址", "保存 Ditto 监听地址", |p| p.ditto_listen.clone(), |p, v| p.ditto_listen = v.into()))
        .child(pref_text(ui.clone(), "Ditto 共享密码", "保存 Ditto 共享密码", |p| p.ditto_password.clone(), |p, v| p.ditto_password = v.into()).masked(true))
        .child(pref_text(ui, "远端 Ditto 地址（主机:端口）", "保存远端 Ditto 地址", |p| p.ditto_remote.clone(), |p, v| p.ditto_remote = v.into()))
        .child(hint("默认关闭，监听本机 23443。接收远端推送时，请在 Ditto 中填写本机可达地址和相同共享密码。"))
}

fn privacy(ui: Ui) -> impl IntoElement {
    let export = ui.clone();
    let import = ui.clone();
    let pending = ui.clone();
    surface()
        .child(title("隐私与备份"))
        .child(hint(
            "安卓采用前台手动记录，遵循系统剪贴板访问限制。排除表达式匹配的文字不会进入历史。",
        ))
        .child(
            pref_text(
                ui.clone(),
                "排除的应用（每行一个）",
                "保存排除的应用",
                |p| p.excluded_apps.clone(),
                |p, v| p.excluded_apps = v.into(),
            )
            .multiline(true),
        )
        .child(pref_text(
            ui.clone(),
            "排除内容的正则表达式（可留空）",
            "保存排除正则",
            |p| p.exclude_pattern.clone(),
            |p, v| p.exclude_pattern = v.into(),
        ))
        .child(pref_toggle(
            ui.clone(),
            "每日自动备份",
            |p| p.backup_daily,
            |p, v| p.backup_daily = v,
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    action("导出全部本地记录", false, move || {
                        let ui = export.clone();
                        if ui.pending() {
                            return;
                        }
                        ui.picking.set(true);
                        spawn(async move {
                            let result = pick_save_path(
                                nsh_core::file_dialog::SaveDialog::new()
                                    .file_name("yank-backup.json"),
                            )
                            .await;
                            ui.picking.set(false);
                            match result {
                                Ok(Some(path)) => ui.send(Command::Export(path)),
                                Err(error) => ui.alert.set(crate::l10n::message(
                                    "无法选择导出文件：{error}",
                                    &[("error", error.to_string())],
                                )),
                                _ => {}
                            }
                        });
                    })
                    .disabled(move || pending.pending()),
                )
                .child(
                    action("导入备份", false, move || {
                        let ui = import.clone();
                        if ui.pending() {
                            return;
                        }
                        ui.picking.set(true);
                        spawn(async move {
                            let result =
                                pick_paths(nsh_core::file_dialog::OpenDialog::files()).await;
                            ui.picking.set(false);
                            match result {
                                Ok(Some(paths)) => {
                                    if let Some(path) = paths.into_iter().next() {
                                        ui.send(Command::Import(path));
                                    }
                                }
                                Err(error) => ui.alert.set(crate::l10n::message(
                                    "无法选择导入文件：{error}",
                                    &[("error", error.to_string())],
                                )),
                                _ => {}
                            }
                        });
                    })
                    .disabled({
                        let ui = ui.clone();
                        move || ui.pending()
                    }),
                ),
        )
        .child(recovery_controls(ui.clone()))
        .child(form_feedback(ui))
}
