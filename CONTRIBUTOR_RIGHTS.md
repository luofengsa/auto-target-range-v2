<!-- SPDX-License-Identifier: Apache-2.0 -->
# 贡献者权益与版权链

本文件说明 auto-target-range-v2 如何记录贡献者权利、授权路径以及发布后的权利传承。本文件是治理说明，不修改 Apache License 2.0 或 DCO 1.1 的条款；与 LICENSE 冲突时以 LICENSE 为准。

## 项目来源与权利承继

- 本仓库是 SpiritScout（灵枢，https://github.com/FLIAZ/SpiritScout）的修改与扩展版本。上游作品版权归 FLIAZ 及上游贡献者所有，按 Apache-2.0 授权；详见 NOTICE 与 .github/CONTRIBUTORS.md。
- 仓库已移交 luofengsa 组织维护。本仓库的修改与新增内容版权归 luofengsa 及各贡献者所有；仓库移交与维护权归属不改变上游作者与各贡献者对其贡献保留的权利。
- 贡献者保留自己原创贡献的版权，不向组织或维护者转让；贡献者按 Apache-2.0 第 2 条授予版权许可，并按第 3 条授予适用的专利许可；第 6 条保留商标权。
- 本项目不要求 CLA。贡献者通过 DCO 1.1 的 Signed-off-by 证明其有权按 Apache-2.0 提交贡献。
- 已按 Apache-2.0 发布的贡献，其许可对已发布的副本持续有效。贡献者可以停止后续贡献，已发布版本继续按原许可证使用。

## 权益链

1. **来源：DCO 1.1。** 原创贡献由提交者使用 `git commit -s` 签署；基于上游或其他开源作品的贡献保留原版权、LICENSE、NOTICE 与来源说明，仅在原许可证允许时提交并标注修改。来自他人的贡献须有原作者符合 DCO 的认证记录。
2. **记录：Git 历史与签名。** 每个非合并提交的说明末尾包含 `Signed-off-by: 姓名 <邮箱>`，签名邮箱与提交作者或提交者邮箱一致。Git 历史、Signed-off-by、NOTICE 与 .github/CONTRIBUTORS.md 共同构成可追溯记录。
3. **历史与生效范围。** DCO 流程自本次许可证与贡献治理提交起生效；历史提交的既有版权与许可保持不变，不因历史提交缺少签名而失效。治理提交之后的新提交需要签名。
4. **合并与发布。** 维护者合并前核对 DCO、内容来源与许可证兼容性，保留原版权、LICENSE、NOTICE、第三方声明与修改说明。上游同步、重写或移植代码时均保留 FLIAZ 及上游贡献者的署名和许可。
5. **下游使用。** 项目修改与新增内容按 Apache-2.0 发布；第三方材料保留各自许可证。下游使用、修改、再分发时遵守 Apache-2.0，包括保留版权、许可与 NOTICE 声明，以及对修改文件标注修改。
6. **更正与署名。** 贡献者可在 .github/CONTRIBUTORS.md 补充署名与角色；如发现归属、署名或来源记录有误，可通过仓库 Issue 或维护者联系渠道提出更正。名单是致谢与角色记录，具体版权归属以源文件头、NOTICE、DCO 签名与 Git 历史为准。

## 维护者义务

- 维护 LICENSE、NOTICE、源文件 SPDX 头、上游与第三方声明及贡献者记录；
- 合并前核对 DCO 签名与许可证兼容性；
- 审核新引入的第三方代码、数据与文档，保留原版权、许可和修改说明；
- 保留上游版权、作者与贡献者记录，正确标注修改与新增内容。

## 文件索引

| 文件 | 作用 |
| --- | --- |
| LICENSE | Apache License 2.0 完整条款 |
| NOTICE | 项目版权、上游修改与第三方声明 |
| DCO | Developer Certificate of Origin 1.1 原文 |
| .github/CONTRIBUTORS.md | 上游与本仓库贡献者署名及角色记录 |
| .github/CONTRIBUTING.md | 开发、提交签名与许可流程 |
| .github/PULL_REQUEST_TEMPLATE.md | PR 的 DCO 与许可核对清单 |
| scripts/check-dco.sh | 本地检查提交范围中的 DCO 签名 |
