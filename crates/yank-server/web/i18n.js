"use strict";
(() => {
const dictionaries = {
  "zh": {
    "records.loading": "正在加载记录…",
    "records.single": "1 条记录",
    "search.clear": "清除搜索",
    "settings.switch": "切换账号",
    "search.filtered.title": "此分类暂无记录",
    "search.filtered.description": "查看全部记录，或选择其他内容类型。",
    "search.resetView": "查看全部记录",
    "page.title": "Yank · 剪贴板空间",
    "brand.tagline": "连接你的剪贴板",
    "workspace.name": "我的剪贴板空间",
    "workspace.hosted": "自托管空间",
    "workspace.server": "服务器",
    "nav.library": "资料库",
    "nav.main": "主导航",
    "nav.all": "全部记录",
    "nav.pinned": "收藏",
    "nav.devices": "设备与中继",
    "nav.accounts": "账号管理",
    "nav.types": "内容类型",
    "kind.text": "文字",
    "kind.link": "链接",
    "kind.image": "图片",
    "kind.files": "文件",
    "kind.code": "代码",
    "kind.color": "颜色",
    "privacy.title": "数据由你掌控",
    "privacy.upload": "客户端决定是否上传存储",
    "settings.open": "连接与外观",
    "workspace.short": "我的空间",
    "status.disconnected": "尚未连接",
    "status.signedOut": "尚未登录",
    "theme.label": "切换外观",
    "theme.initial": "外观 · 自动",
    "connect": "连接服务器",
    "library.eyebrow": "剪贴板资料库",
    "library.title": "剪贴板记录",
    "library.description": "搜索已上传的记录，选择一条查看内容。",
    "refresh": "刷新记录",
    "search.placeholder": "搜索内容、标题或收藏板…",
    "search.label": "搜索剪贴板",
    "records.connect": "连接后查看记录",
    "export": "导出本页",
    "records.label": "剪贴板记录",
    "records.content": "内容",
    "records.sourceTime": "来源 / 时间",
    "empty.connect.title": "先连接你的空间",
    "empty.connect.description": "登录账号，查看已上传的记录。",
    "empty.local": "未上传的本地记录只在对应客户端中可见。",
    "more": "加载更多",
    "detail.label": "内容详情",
    "detail.preview": "内容预览",
    "detail.close.label": "关闭详情",
    "close": "关闭",
    "detail.choose": "选择一条记录",
    "detail.choose.hint": "查看完整内容和格式",
    "copy": "复制文字",
    "copy.record": "复制“{title}”的文字",
    "delete.label": "删除记录",
    "delete": "删除",
    "footer.storage": "本地优先 · 自主存储",
    "footer.select": "↑ ↓ 选择",
    "footer.copy": "复制",
    "accounts.privacy": "账号隔离，各自掌控数据",
    "accounts.description": "新账号由管理员创建。每个账号拥有独立的存储和设备发现范围。",
    "accounts.users": "用户账号",
    "accounts.create": "创建账号",
    "username": "用户名",
    "password.initial": "初始密码",
    "accounts.grant": "授予管理员权限",
    "devices.control": "设备发现与数据存储，分别由你控制",
    "devices.description": "设备码配对需要对端确认。中继只转发加密数据；启用上传后，内容才会存入此服务器。",
    "devices.online": "在线设备",
    "devices.mode": "默认中继 · 可切换直连 / 自动 NAT",
    "devices.scope": "此处显示最近 90 秒内向本服务器登记的设备；配对、解除绑定和连接模式请在客户端管理。",
    "settings.eyebrow": "你的空间",
    "settings.title": "登录你的空间",
    "password.changeAction": "修改密码…",
    "logout": "退出账号",
    "settings.close": "关闭设置",
    "settings.description": "使用管理员创建的账号登录。客户端与管理页使用同一账号，数据按账号隔离。",
    "password": "密码",
    "password.placeholder": "输入密码",
    "remember": "保持登录",
    "settings.footer": "你的服务 · 你的数据",
    "settings.submit": "连接空间",
    "password.change": "修改密码",
    "cancel": "取消",
    "password.revoke": "密码更新后，该账号的全部登录会话将失效，需要重新登录。",
    "password.current": "当前密码",
    "password.new": "新密码",
    "password.hint": "8–1024 字节；中文通常每字占 3 字节。",
    "password.update": "更新密码",
    "auth.error": "请检查用户名和密码，或重新登录。",
    "logout.done": "已退出账号",
    "binary.hint": "此条目包含二进制格式，请在原生客户端预览和复制。",
    "unpin": "取消收藏",
    "pin": "收藏",
    "meta.source": "来源",
    "meta.time": "时间",
    "meta.formats": "格式",
    "meta.collection": "收藏板",
    "meta.unfiled": "未分类",
    "record.label": "剪贴板记录",
    "record.untitled": "未命名内容",
    "record.pinned": "已收藏",
    "empty.connected": "登录账号，查看已上传的记录。未上传的本地记录只在对应客户端中可见。",
    "empty.search.title": "没有匹配的记录",
    "empty.library.title": "空间还很安静",
    "empty.search.description": "换个关键词，或选择其他内容类型。",
    "empty.library.description": "在客户端启用上传后，记录会出现在这里。本地和中继模式不会上传存储。",
    "devices.waiting": "在线 · 等待客户端配对",
    "devices.identity": "设备身份已登记，只有双方确认绑定后才交换数据。",
    "devices.empty": "还没有在线设备。请在客户端设置服务器连接。",
    "settings.connected": "连接设置",
    "status.failed": "连接失败",
    "copy.done": "已复制，可以接着使用了",
    "copy.error": "浏览器未允许复制，请使用 HTTPS 或手动选择文字复制。",
    "delete.done": "记录已删除，删除状态会同步到设备。",
    "delete.confirm": "删除此记录？删除状态会同步到已配对设备和启用存储的客户端。",
    "accounts.title": "账号",
    "accounts.admin": "管理员",
    "accounts.user": "用户",
    "accounts.delete": "删除账号",
    "accounts.reset": "重置密码…",
    "accounts.created": "账号已创建",
    "password.updated": "密码已更新，该账号的全部会话已撤销",
    "password.error": "当前密码不正确，或新密码长度不在 8–1024 字节之间。中文通常每字占 3 字节。",
    "password.invalid": "密码需为 8–1024 字节；中文通常每字占 3 字节。",
    "language.label": "语言",
    "language.zh": "中文",
    "language.en": "English",
    "theme.system": "自动",
    "theme.light": "浅色",
    "theme.dark": "深色",
    "theme.value": "外观 · {name}",
    "request.error": "请求失败 ({status})",
    "request.network": "无法连接服务器，请检查网络后重试。",
    "request.forbidden": "没有权限执行此操作，或服务器未启用存储。",
    "request.invalid": "请求无效，请检查输入内容。",
    "request.conflict": "账号已存在，请使用其他用户名。",
    "request.missing": "找不到请求的记录或账号。",
    "request.rate": "尝试次数过多，请稍后重试。",
    "request.server": "服务暂时不可用，请稍后重试。",
    "accounts.invalid": "用户名需为 1–80 字节，密码需为 8–1024 字节，且用户名不能重复。",
    "record.formats": "{count} 个内容格式",
    "records.count": "{count} 条记录",
    "records.countMore": "{count} 条记录 · 还有更多",
    "status.signedIn": "{username} · 已登录",
    "export.done": "已导出当前加载的 {count} 条记录",
    "accounts.deleteConfirm": "删除 {username} 的账号并撤销登录？",
    "password.resetTitle": "重置 {username} 的密码",
    "date": "{value}",
    "relativeDate": "{value}", "dayGroup": "{value}", "day.today": "今天", "day.yesterday": "昨天",
    "export.all": "导出全部", "export.allDone": "已导出全部记录", "export.loading": "正在导出…",
    "bulk.selectAll": "选择已加载记录", "bulk.delete": "删除所选", "bulk.clear": "取消选择",
    "bulk.count": "已选 {count} 条", "bulk.confirm": "删除选中的 {count} 条记录？删除状态会同步到其他设备。",
    "bulk.done": "已删除 {count} 条", "bulk.partial": "已删除 {count} 条，其余记录未删除，请重试。",
    "bulk.record": "选择记录：{title}"
  },
  "en": {
    "records.loading": "Loading records…",
    "records.single": "1 record",
    "search.clear": "Clear search",
    "settings.switch": "Switch account",
    "search.filtered.title": "No records in this view",
    "search.filtered.description": "View all records or choose another content type.",
    "search.resetView": "View all records",
    "page.title": "Yank · Clipboard workspace",
    "brand.tagline": "YOUR CLIPBOARD, CONNECTED",
    "workspace.name": "My clipboard workspace",
    "workspace.hosted": "Self-hosted workspace",
    "workspace.server": "SERVER",
    "nav.library": "Library",
    "nav.main": "Main navigation",
    "nav.all": "All records",
    "nav.pinned": "Pinned",
    "nav.devices": "Devices & relay",
    "nav.accounts": "Accounts",
    "nav.types": "Content types",
    "kind.text": "Text",
    "kind.link": "Links",
    "kind.image": "Images",
    "kind.files": "Files",
    "kind.code": "Code",
    "kind.color": "Color",
    "privacy.title": "Your data, your control",
    "privacy.upload": "Clients choose whether to upload",
    "settings.open": "Connection & appearance",
    "workspace.short": "My workspace",
    "status.disconnected": "Not connected",
    "status.signedOut": "Not signed in",
    "theme.label": "Change appearance",
    "theme.initial": "Appearance · System",
    "connect": "Connect to server",
    "library.eyebrow": "CLIPBOARD LIBRARY",
    "library.title": "Clipboard records",
    "library.description": "Search uploaded records. Select one to view its contents.",
    "refresh": "Refresh records",
    "search.placeholder": "Search content, titles or collections…",
    "search.label": "Search clipboard",
    "records.connect": "Connect to view records",
    "export": "Export this page",
    "records.label": "Clipboard records",
    "records.content": "Content",
    "records.sourceTime": "Source / time",
    "empty.connect.title": "Connect to your workspace",
    "empty.connect.description": "Sign in to view uploaded records.",
    "empty.local": "Local records that have not been uploaded are only visible on their client.",
    "more": "Load more",
    "detail.label": "Record details",
    "detail.preview": "Content preview",
    "detail.close.label": "Close details",
    "close": "Close",
    "detail.choose": "Select a record",
    "detail.choose.hint": "View its full content and formats",
    "copy": "Copy text",
    "copy.record": "Copy text from “{title}”",
    "delete.label": "Delete record",
    "delete": "Delete",
    "footer.storage": "Local first · Storage by choice",
    "footer.select": "↑ ↓ Select",
    "footer.copy": "Copy",
    "accounts.privacy": "Separate accounts, personal control",
    "accounts.description": "Administrators create accounts. Each account has its own storage and device discovery scope.",
    "accounts.users": "User accounts",
    "accounts.create": "Create account",
    "username": "Username",
    "password.initial": "Initial password",
    "accounts.grant": "Grant administrator access",
    "devices.control": "Control device discovery and storage separately",
    "devices.description": "Pairing by device code requires confirmation on the other device. The relay forwards encrypted data; content is stored here only when uploading is enabled.",
    "devices.online": "Online devices",
    "devices.mode": "Relay by default · Direct / automatic NAT available",
    "devices.scope": "Devices registered with this server in the last 90 seconds appear here. Manage pairing, unpairing and connection modes in the client.",
    "settings.eyebrow": "YOUR WORKSPACE",
    "settings.title": "Sign in to your workspace",
    "password.changeAction": "Change password…",
    "logout": "Sign out",
    "settings.close": "Close settings",
    "settings.description": "Sign in with an account created by an administrator. Use the same account in clients and this page; data is isolated by account.",
    "password": "Password",
    "password.placeholder": "Enter your password",
    "remember": "Keep me signed in",
    "settings.footer": "Your server · Your data",
    "settings.submit": "Connect to workspace",
    "password.change": "Change password",
    "cancel": "Cancel",
    "password.revoke": "Updating the password revokes every session for this account. Sign in again to continue.",
    "password.current": "Current password",
    "password.new": "New password",
    "password.hint": "8–1024 bytes; a Chinese character usually uses 3 bytes.",
    "password.update": "Update password",
    "auth.error": "Check your username and password, or sign in again.",
    "logout.done": "Signed out",
    "binary.hint": "This record contains binary formats. Preview and copy it in the native client.",
    "unpin": "Unpin",
    "pin": "Pin",
    "meta.source": "Source",
    "meta.time": "Time",
    "meta.formats": "Formats",
    "meta.collection": "Collection",
    "meta.unfiled": "Unfiled",
    "record.label": "Clipboard record",
    "record.untitled": "Untitled content",
    "record.pinned": "Pinned",
    "empty.connected": "Sign in to view uploaded records. Local records that have not been uploaded are only visible on their client.",
    "empty.search.title": "No matching records",
    "empty.library.title": "No records yet",
    "empty.search.description": "Try another keyword or content type.",
    "empty.library.description": "Enable uploading in a client to see records here. Local and relay modes do not upload records for storage.",
    "devices.waiting": "Online · Waiting for client pairing",
    "devices.identity": "Device identity registered. Data is exchanged only after both sides confirm pairing.",
    "devices.empty": "No devices online yet. Configure the server connection in a client.",
    "settings.connected": "Connection settings",
    "status.failed": "Connection failed",
    "copy.done": "Copied and ready to use",
    "copy.error": "The browser blocked copying. Use HTTPS or select and copy the text manually.",
    "delete.done": "Record deleted. The deletion will sync to devices.",
    "delete.confirm": "Delete this record? The deletion will sync to paired devices and clients with storage enabled.",
    "accounts.title": "Accounts",
    "accounts.admin": "Administrator",
    "accounts.user": "User",
    "accounts.delete": "Delete account",
    "accounts.reset": "Reset password…",
    "accounts.created": "Account created",
    "password.updated": "Password updated. All sessions for this account have been revoked.",
    "password.error": "The current password is incorrect, or the new password is outside 8–1024 bytes. A Chinese character usually uses 3 bytes.",
    "password.invalid": "Passwords must be 8–1024 bytes; a Chinese character usually uses 3 bytes.",
    "language.label": "Language",
    "language.zh": "中文",
    "language.en": "English",
    "theme.system": "System",
    "theme.light": "Light",
    "theme.dark": "Dark",
    "theme.value": "Appearance · {name}",
    "request.error": "Request failed ({status})",
    "request.network": "Unable to reach the server. Check your connection and try again.",
    "request.forbidden": "Permission denied, or server storage is disabled.",
    "request.invalid": "Invalid request. Check your input.",
    "request.conflict": "This account already exists. Choose another username.",
    "request.missing": "The requested record or account was not found.",
    "request.rate": "Too many attempts. Please try again later.",
    "request.server": "The service is temporarily unavailable. Please try again later.",
    "accounts.invalid": "Use a unique username of 1–80 bytes and a password of 8–1024 bytes.",
    "record.formats": "{count} content formats",
    "records.count": "{count} records",
    "records.countMore": "{count} records · More available",
    "status.signedIn": "{username} · Signed in",
    "export.done": "Exported {count} currently loaded records",
    "accounts.deleteConfirm": "Delete {username}’s account and revoke their sessions?",
    "password.resetTitle": "Reset password for {username}",
    "date": "{value}",
    "relativeDate": "{value}", "dayGroup": "{value}", "day.today": "Today", "day.yesterday": "Yesterday",
    "export.all": "Export all", "export.allDone": "Exported all records", "export.loading": "Exporting…",
    "bulk.selectAll": "Select loaded records", "bulk.delete": "Delete selected", "bulk.clear": "Clear selection",
    "bulk.count": "{count} selected", "bulk.confirm": "Delete {count} selected records? Deletions sync to other devices.",
    "bulk.done": "Deleted {count} records", "bulk.partial": "Deleted {count} records. Remaining records were not deleted; try again.",
    "bulk.record": "Select record: {title}"
  }
};
// Reuse formatters while rendering or relocalizing long histories.
const relativeFormat = {
  zh: new Intl.RelativeTimeFormat("zh-CN", {numeric:"auto"}),
  en: new Intl.RelativeTimeFormat("en-US", {numeric:"auto"})
};
const supported = value => value === "zh" || value === "en";
const browserLanguage = languages => {
  for (const value of languages || []) {
    const base = String(value).toLowerCase().split("-")[0];
    if (supported(base)) return base;
  }
  return "en";
};
function initialLanguage(storage, languages) {
  let saved;
  try { saved = storage?.getItem("yank.language"); } catch {}
  return supported(saved) ? saved : browserLanguage(languages);
}
let storage;
try { storage = globalThis.localStorage; } catch {}
let language = initialLanguage(storage, globalThis.navigator?.languages || [globalThis.navigator?.language]);
const listeners = new Set();
function t(key, params = {}) {
  if (!Object.hasOwn(dictionaries[language], key)) throw new Error(`Unknown translation key: ${key}`);
  if (key === "date") params = {value: new Date(params.timestamp * 1000).toLocaleString(language === "zh" ? "zh-CN" : "en-US", {month:"short",day:"numeric",hour:"2-digit",minute:"2-digit"})};
  if (key === "relativeDate") {
    const elapsed = Math.max(0, Math.floor(Date.now() / 1000) - params.timestamp);
    const [unit, divisor] = elapsed < 60 ? ["second",1] : elapsed < 3600 ? ["minute",60] : elapsed < 86400 ? ["hour",3600] : ["day",86400];
    params = {value: relativeFormat[language].format(-Math.floor(elapsed / divisor), unit)};
  }
  if (key === "dayGroup") {
    const date = new Date(params.timestamp * 1000), today = new Date(), yesterday = new Date();
    yesterday.setDate(today.getDate() - 1);
    params = {value: date.toDateString() === today.toDateString() ? t("day.today") : date.toDateString() === yesterday.toDateString() ? t("day.yesterday") : date.toLocaleDateString(language === "zh" ? "zh-CN" : "en-US", {year:"numeric",month:"short",day:"numeric"})};
  }
  return dictionaries[language][key].replace(/\{(\w+)\}/g, (_, name) => String(params[name] ?? ""));
}
function msg(key, params = {}) { return {key, params, toString: () => t(key, params)}; }
function setText(element, value) {
  if (value && typeof value === "object" && value.key) {
    element.dataset.i18n = value.key;
    element.dataset.i18nParams = JSON.stringify(value.params);
  } else {
    delete element.dataset.i18n;
    delete element.dataset.i18nParams;
  }
  element.textContent = String(value ?? "");
}
function translate(root = globalThis.document) {
  if (!root) return;
  root.documentElement.lang = language === "zh" ? "zh-CN" : "en";
  root.querySelectorAll("[data-i18n]").forEach(el => {
    el.textContent = t(el.dataset.i18n, JSON.parse(el.dataset.i18nParams || "{}"));
  });
  for (const attribute of ["aria-label", "placeholder", "title"]) {
    root.querySelectorAll(`[data-i18n-${attribute}]`).forEach(el => el.setAttribute(attribute, t(el.getAttribute(`data-i18n-${attribute}`))));
  }
  root.querySelectorAll("[data-language]").forEach(selector => { selector.value = language; });
}
function setLanguage(value) {
  language = supported(value) ? value : browserLanguage(globalThis.navigator?.languages);
  try { globalThis.localStorage?.setItem("yank.language", language); } catch {}
  translate();
  listeners.forEach(listener => listener(language));
}
const api = {dictionaries, browserLanguage, initialLanguage, t, msg, setText, translate, setLanguage, get language() { return language; }, subscribe(listener) { listeners.add(listener); return () => listeners.delete(listener); }};
globalThis.YankI18n = api;
if (typeof module !== "undefined") module.exports = api;
if (globalThis.document) {
  translate();
  document.querySelectorAll("[data-language]").forEach(selector => selector.addEventListener("change", event => setLanguage(event.target.value)));
}
})();
