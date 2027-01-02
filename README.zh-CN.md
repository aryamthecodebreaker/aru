<p align="center"><img src="src-tauri/icons/128x128.png" width="88" alt="Aru 图标"></p>

<h1 align="center">Aru</h1>

<p align="center"><b>屏幕顶部的灵动岛，装下你的一天。</b><br>
在这里批准 Claude Code 和 Codex 的命令，也能回答 Claude 的提问、启动它的计划。<br>
邮件、日历、音乐、AI 额度也都在同一个岛上。支持 Windows、Mac 和 Linux。<br>
免费开源，数据留在你自己的电脑里。</p>

<p align="center"><a href="README.md">English</a> · 简体中文</p>

<p align="center">
  <a href="https://github.com/aryamthecodebreaker/aru/releases/latest"><b>下载</b></a> ·
  <a href="https://tryaru.app">官网</a> ·
  <a href="#安装">一行命令安装</a>
</p>

> Aru 的界面目前只有英文。

## 编程助手，一眼看清

<p align="center"><img src="docs/media/agents.gif" width="760" alt="在岛上回答 Claude Code 的提问、批准 Codex 的命令、启动 Claude 的计划"></p>

同时开着几个终端跑 Claude Code 或 Codex，不用再来回切换窗口。谁在工作、谁在等你、谁已经完成，岛上都会显示；需要你时它会亮起来，点一下就能处理。

| 助手 | 显示状态 | 允许或拒绝命令 | 回答提问、启动计划 | 用量 |
| --- | --- | --- | --- | --- |
| Claude Code | 工作中、等你、完成 | 支持 | 支持 | 5 小时和每周额度、token、项目 |
| Codex | 工作中、等你、完成 | 支持 | 不支持 | 5 小时和每周额度 |
| Antigravity | 工作中、等你、完成 | 支持 | 不支持 | 调用次数和 token |
| T3 Code | 工作中、等你、完成；可在 Cloud tasks 中发起任务并查看回答 | 仅限其中运行的 Claude Code | 不支持 | T3 Code 读取到的各代理限额 |
| ZCode | 工作中、等你、完成 | 不支持 | 不支持 | 无 |

想回到终端时，点 **Show terminal**，对应的窗口会来到最前面（Linux 上需要 X11 窗口）。

Aru 通过这些工具自带的 hooks 接收事件，只在本机 `127.0.0.1` 上通信。Aru 没有运行时，Claude Code 和 Codex 会照常在终端里询问你。

**开启方法**

1. **Claude Code：** 在设置里点 **Connect Claude Code**，再打开 **Approve from the notch**，然后新开一个会话。
2. **Codex：** 打开 **Approve Codex from the notch**。Codex 会问一次是否信任 Aru 的 hooks。

## 岛上还有什么

| | |
|---|---|
| <img src="docs/media/notch-home.jpg" alt="主页面板"> | <img src="docs/media/ai-usage.jpg" alt="AI 用量"> |
| **主页。** 下一场会议、未读邮件、正在播放和 AI 额度。 | **AI 用量。** Claude 和 Codex 的 5 小时与每周额度。 |
| <img src="docs/media/inbox.jpg" alt="收件箱"> | <img src="docs/media/calendar.jpg" alt="日历"> |
| **收件箱。** 多个邮箱放在一起看。 | **日历。** 所有日历合成一周视图。 |

此外还有天气、计时器、剪贴板历史、按应用调节音量、任务管理器、命令栏和一组小工具。用不到的面板可以关掉。

<sub>截图里都是虚构的演示数据。</sub>

## 安装

**Windows 10 和 11**（PowerShell）

```powershell
irm https://tryaru.app/install.ps1 | iex
```

**Mac 或 Linux**（终端）

```sh
curl -fsSL https://tryaru.app/install.sh | bash
```

脚本会从 GitHub 下载最新版本并校验 SHA-256，只为当前用户安装，不需要管理员权限。也可以在 [Releases](https://github.com/aryamthecodebreaker/aru/releases/latest) 手动下载。

Aru 还没有代码签名。手动下载安装包时，Windows 可能会显示“Windows 已保护你的电脑”，点 **更多信息**，再点 **仍要运行**。

## 隐私

没有账号，没有服务器，没有遥测。只有你开启的功能会联网，并且直接连接对应的服务，例如天气或你的邮箱。完整清单见 [PRIVACY.md](PRIVACY.md)。

## 参与开发

Aru 使用 Tauri、Rust 和 React。没有 Rust 环境也能开发界面：`npm install` 之后运行 `npm run demo`。详见 [CONTRIBUTING.md](CONTRIBUTING.md)，欢迎提交 [Issue](https://github.com/aryamthecodebreaker/aru/issues)，中文也可以。

如果 Aru 对你有用，欢迎点一个 Star，让更多人看到它。

## 许可证

[MIT](LICENSE)
