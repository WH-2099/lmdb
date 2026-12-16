# LMDB 模型元数据目录

LMDB 从作者仓库、型号目录和发布文章采集模型元数据，生成可直接用 SQL 读取的 `catalog.sqlite`。
按型号 ID 可以查到属性、适用条件和出处，按原文位置可以反查一段话描述或比较了哪些型号。
同一段文字可以描述多款型号，同一型号也可以有多条来源各异的声明。
每条声明都记录原文位置、对应主体和绑定理由，来自 JSON、表格和正文的材料共用这套规则。
首批实测了跨厂商字段、型号归属和离线重建。[采集记录](docs/first-batch.md)
换机接手时可直接查询随分支保存的首批 SQLite，再从型号错绑和目录身份失配开始修复。[开发交接](docs/handoff.md) · [修复计划](docs/repair-plan.md)

## 采集和交付

使用 Rust 1.100.1 和 C 编译器构建。
Linux 还需要 pkg-config 和 OpenSSL 开发库，SQLite 随 Rust 程序编译。
以下命令从空批次开始，在线获取材料，再从本地原件生成交付文件。

```sh
cargo build --locked
target/debug/model-catalog fetch --batch work/batches/first
target/debug/model-catalog build --batch work/batches/first --output work/catalog.sqlite
target/debug/model-catalog verify --catalog work/catalog.sqlite
sqlite3 -readonly -header work/catalog.sqlite < examples/read.sql
```

每次独立采集使用新的批次目录。
对同一批次重复运行 `fetch` 会使用该批次固定的来源计划，复用原件摘要仍然正确的成功请求，重试失败项。
`batch.json` 记下请求结果、时间、最终 URL 和摘要，`objects/` 按摘要保存原件和采集时的配置。
SQLite 目录交付经过选取的事实、来源位置及可用状态。
本分支也保存了这次交接的三批采集原件，可用来离线重建首批目录。[恢复步骤](docs/handoff.md#恢复采集原件)

更新字段、词表或归属决定后，可用原来的批次离线重算。
目录中的 `capture_revision` 和 `dictionary_revision` 可以分别查到采集规则和此次解释所用规则的摘要。
重算保留原始取得时间。
必需输入缺失、原件摘要错误、预期归属不符或数据库校验失败时，上一份完整文件仍可读取。

```sh
target/debug/model-catalog build --batch work/batches/first --registry config/registry.json --output work/catalog.sqlite
```

## 维护来源与字段

[来源配置](config/registry.json) 登记发布者、托管方、采样范围、请求地址、版本、访问前提与哪些输入必需。
`profiles` 说明怎样在 JSON 对象、数组或按 ID 编排的目录里定位记录。
`field_inventory` 枚举实际读到的原路径和形态，给出出现次数、涉及的记录数和一个可回查的具体位置。
路径中的 `*` 表示数组位置，字面星号在统计路径中写作 `~2`，具体位置使用标准 JSON Pointer。
跨批比较时按来源、profile、路径和形态相联，同时检查两批各自的采样范围。
[变化查询](examples/changes.sql) 对照两次成功取得的相同请求，列出新路径、原路径的新类型，以及 `raw_json` 中首次见到的原词。

```sh
sqlite3 -bail -readonly -header work/catalog.sqlite <<'SQL'
ATTACH 'file:work/previous.sqlite?mode=ro' AS previous;
.read examples/changes.sql
SQL
```

`fields` 声明字段的主体、类型、单位和取值依据。
同名上游属性要经过对应来源与路径的映射才能作为同一属性读取。
词条以 `(scheme, code)` 为稳定标识，展示名和定义可随词典修订。
型号、服务和制品各有命名空间，基础型号、仓库引用和权重分片通过有出处的关系连接。
人工确认的外部 ID 可以指向同一主体。

`documents` 为发布表保留行头与取值列，为段落保留型号锚点、取值片段及条件。
表格定位从 1 开始计数。
段落定位中的字节范围针对合并文本节点、折叠空白并统一不换行连字符后的文字。
对关键段落固定文字摘要，措辞变化后保留候选供复核。
独立编写的 `checks` 同时列出必须出现和禁止出现的归属。

`reviews` 可以对任何材料中的单条陈述纠正主体。
每项决定指定目标、原件 SHA-256、取值位置、字段及理由。
一个候选被否决后，原决定仍留在 `binding`，最新决定可从 `current_binding` 读取。
新原件与被审核原件不同，`review_scope.applied` 为 0。

## 下游读取

SQLite 的 `catalog_meta.format_major` 和采集清单的 `version` 均为 `1`。
查询按名称选择所需列，用 `field_code` 和词条代码识别属性及枚举值。
表、视图和公开列的说明随 `table_doc`、`column_doc` 交付。

| 需要回答的问题 | 从哪里读 |
| --- | --- |
| 某个型号的参数及条件是什么 | `model_field` 给出有类型的单值，冲突时返回 `conflict` 和空值。每条原始依据可从 `model_field_evidence` 找到。 |
| 原文里的属性属于谁，谁只是比较对象 | 从 `fragment`、`statement` 到 `current_binding`，核对角色、确认状态、主体锚点和理由。 |
| 哪些字段和取值已经归一 | 查 `field_def`、`source_field_map`、`term` 和 `term_alias`。待归一原词查 `unmapped_term`，未映射的原字段查 `field_inventory`。 |
| 数据缺在哪里 | `observation` 区分未请求、HTTP 失败、响应形态无效和确实为空。`statement` 区分缺键、显式空值、部分可读和完整值。 |

开放词表中的陌生代码保留为未知，其他独立属性可以继续读取。
无序集合可肯定已知成员，只有来源明确列全且写端和读端都认识每个成员时，才能由缺席推断不支持。
有序序列保留位置，陌生单位或限定条件使相关数值暂缓解释。
只有已观察到适用的父对象而键确实缺席时，才允许按登记规则推导默认值。
默认依据在 `source_field_map.default_basis`，已推导的值标作 `default`。

[SQL 示例](examples/read.sql) 可以直接在 SQLite 命令行执行。
Rust 下游还可使用 `reader::Reader`，按自己的可识别词表读单值和集合成员。

## 检查

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

集成测试通过本地 HTTP 服务运行真实采集器、建库工具和下游读者。
23 个字段判例用同一套读者检查原始映射和补充映射后的结果，覆盖陌生取值、部分可读的集合和带依据的默认值。[字段判例](tests/fixtures/field_readings.tsv)
