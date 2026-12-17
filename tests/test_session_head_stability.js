// SPDX-FileCopyrightText: 2026 FLIAZ and Contributors
// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

"use strict";
const assert = require("node:assert/strict"), fs = require("node:fs"), path = require("node:path"), vm = require("node:vm");
const views = fs.readFileSync(path.join(__dirname, "../src/spiritscout/web/static/js/views.js"), "utf8");
const headSource = views.slice(views.indexOf("function renderSessionHead()"), views.indexOf("function renderSessionProxy", views.indexOf("function renderSessionHead()")));
const chipsSource = views.slice(views.indexOf("function flagChipValue"), views.indexOf("/* ================= 拓扑画布"));

const nodes = new Map(), writes = {};
function node(id) {
  if (!nodes.has(id)) {
    let innerHTML = "";
    const value = {dataset: {}, textContent: "", title: "", open: false};
    Object.defineProperty(value, "innerHTML", {
      get: () => innerHTML,
      set: html => { innerHTML = html; writes[id] = (writes[id] || 0) + 1; },
    });
    nodes.set(id, value);
  }
  return nodes.get(id);
}
const state = {
  cur: "sess-a",
  state: {
    session: {session_id: "sess-a", title: "稳定性测试", target: "fixture", status: "running", mode: "ctf",
      phase: "executing", started_at: 10, finished_at: null, paused: false, project_id: "p1"},
    attachments: [], vulns: {by_status: {}}, model_usage: {}, tasks: [], decision_rounds: 3, business_context: {},
  },
};
let elapsed = 0;
const context = vm.createContext(require("./helpers/i18n").context({
  S: state, $: node, TERMINAL: new Set(["completed", "stopped", "failed", "interrupted"]),
  STATUS_CN: {running: "运行中", completed: "已完成"}, MODE_CN: {ctf: "CTF", src: "源码审计"},
  esc: value => String(value),
  showSessionReportTab() {}, renderSessionProxy() {}, syncComposerControl() {}, agentName: String,
  fmtDur: () => `计时${++elapsed}`, projectName: id => id === "p1" ? "项目甲" : id === "p2" ? "项目乙" : "未分类",
  openSession() {}, ProjectsPage: {moveSession() {}}, SessionStorage: {open() {}}, armDelete() {},
  api: async () => ({}), toast() {}, refreshState() {}, startRename() {},
}));
vm.runInContext(headSource + "\n" + chipsSource, context);
const render = () => vm.runInContext("renderSessionHead()", context);
const renderChips = () => vm.runInContext("renderChips()", context);
const meta = node("#s-meta"), ops = node("#s-ops"), err = node("#s-err"), chips = node("#s-chips");
const menu = node("#session-more"), duration = node("#s-meta [data-session-duration]");

render();
assert.equal(writes["#s-meta"], 1, "首次渲染创建状态胶囊");
assert.equal(writes["#s-ops"], 1, "首次渲染创建操作菜单");
assert.equal(writes["#s-err"] || 0, 0, "没有错误时不触碰错误区域");
assert.match(meta.innerHTML, /class="pill running"/);
assert.match(meta.innerHTML, /data-session-duration/);
assert.match(duration.textContent, /计时1/);

for (let i = 0; i < 30; i++) render();
assert.equal(writes["#s-meta"], 1, "只有用时变化时，轮询不能重建状态胶囊或重播运行呼吸动画");
assert.equal(writes["#s-ops"], 1, "相同菜单状态不重复写入");
assert.equal(writes["#s-err"] || 0, 0, "无错误时轮询不写入空错误区域");
assert.match(duration.textContent, /计时31/, "用时文本仍每次轮询实时更新");

state.state.session.status = "completed";
render();
assert.equal(writes["#s-meta"], 2, "会话状态变化时重建一次状态胶囊");
assert.match(meta.innerHTML, /class="pill completed">已完成/);
assert.ok(writes["#s-ops"] >= 2, "任务结束后操作菜单同步启用删除");

state.state.session.status = "running";
state.state.session.paused = true;
render();
assert.equal(writes["#s-meta"], 3, "暂停状态变化需要显示暂停胶囊");
assert.match(meta.innerHTML, /class="pill paused">已暂停/);
state.state.session.paused = false;
render();
assert.equal(writes["#s-meta"], 4, "恢复运行后移除暂停胶囊");

const beforeProject = writes["#s-meta"];
state.state.session.project_id = "p2";
render();
assert.equal(writes["#s-meta"], beforeProject + 1, "切换项目要更新项目按钮");
assert.match(meta.innerHTML, /项目乙/);
state.state.attachments = [{name: "a.txt"}, {name: "b.txt"}];
render();
assert.match(meta.innerHTML, /附件 2/, "新增附件要更新附件按钮");
state.state.session.side_session = {parent_session_id: "sess-parent", agent: "master"};
render();
assert.match(meta.innerHTML, /data-side-parent/, "出现来源会话时添加返回按钮");
const stableMetaWrites = writes["#s-meta"];
for (let i = 0; i < 10; i++) render();
assert.equal(writes["#s-meta"], stableMetaWrites, "新增字段后的重复轮询同样不重建");

const opsBeforeOpen = writes["#s-ops"];
menu.open = true;
render();
assert.equal(writes["#s-ops"], opsBeforeOpen + 1, "用户展开菜单后第一次渲染保留展开状态");
assert.match(ops.innerHTML, /id="session-more" open/);
render();
assert.equal(writes["#s-ops"], opsBeforeOpen + 1, "菜单展开期间的轮询不重建内部链接或按钮");
state.state.session.title = "新标题";
render();
assert.equal(writes["#s-ops"], opsBeforeOpen + 2, "标题变化只更新操作菜单的下载文件名");
assert.match(ops.innerHTML, /id="session-more" open/);
assert.match(ops.innerHTML, /download="新标题\.md"/);
menu.open = false;
render();
assert.equal(writes["#s-ops"], opsBeforeOpen + 3, "菜单关闭后的下次轮询去掉 open 属性");
assert.doesNotMatch(ops.innerHTML, /id="session-more" open/);

state.state.session.error = "测试错误";
render();
assert.equal(writes["#s-err"], 1);
assert.match(err.innerHTML, /err-banner">测试错误/);
render();
assert.equal(writes["#s-err"], 1, "相同错误不重复写入错误区域");
delete state.state.session.error;
render();
assert.equal(writes["#s-err"], 2, "错误消除后清空一次");
assert.equal(err.innerHTML, "");

renderChips();
assert.equal(writes["#s-chips"], 1, "首次渲染生成概览芯片");
for (let i = 0; i < 30; i++) renderChips();
assert.equal(writes["#s-chips"], 1, "相同概览数据不重建芯片");
state.state.tasks = [{status: "running"}];
renderChips();
assert.equal(writes["#s-chips"], 2, "在途任务数变化时更新概览芯片");
assert.match(chips.innerHTML, /<b>1<\/b>在途任务/);
for (let i = 0; i < 10; i++) renderChips();
assert.equal(writes["#s-chips"], 2);

console.log("session head stability: polling preserves status pill/menu nodes, refreshes elapsed text, and only writes changed chips passed");
