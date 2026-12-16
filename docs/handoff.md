# 开发交接 · 2026-12-16

工作分支是 `feat/model-catalog`，项目尚未部署。
一期要从不同供应商取得模型材料，弄清每条规格描述的是哪个型号，再把可比较的字段及其出处交给下游。
Rust 采集器按批保存材料，建库命令离线生成一份可独立查询的 SQLite。
下一项开发工作是修复文档跨章节错绑型号。[修复计划](repair-plan.md)

## 在新机器接手

准备 Rust 1.100.1、C 编译器和 SQLite 命令行。
在 Linux 上构建还需要 pkg-config 和 OpenSSL 开发库。
随分支保存的首批目录可以直接查询，下面的验证只使用本地样本和数据。

```sh
git clone --single-branch --branch feat/model-catalog https://github.com/WH-2099/lmdb.git
cd lmdb
cargo test --locked
cargo run --locked -- verify --catalog research/2026-12-02/catalog.sqlite
sqlite3 -bail -readonly -header research/2026-12-02/catalog.sqlite < examples/read.sql
```

示例的第一项查询应分别读出 Qwen3-8B 的原生上下文 32,768 和启用 YaRN 后的 131,072 tokens，并给出各自的证据位置。

## 现有成果

| 材料 | 可以据此核对什么 |
| --- | --- |
| [11 月 30 日来源普查](../research/2026-11-30/source-survey.md) | 五类结构化记录的 268 条原字段路径、17 个固定修订的仓库，以及容易误归一的字段反例。[字段表](../research/2026-11-30/field-inventory.tsv) · [仓库样本](../research/2026-11-30/hub-sample.tsv) |
| [12 月 2 日首批记录](first-batch.md) | 10 个来源入口、37 个目标、35 个成功，12 个必需目标全部成功。OpenAI 匿名型号请求返回 401，Google 需要凭据的型号 API 本批未请求。[清单](../research/2026-12-02/batch.json) · [当时生成的目录](../research/2026-12-02/catalog.sqlite) |
| [来源和字段配置](../config/registry.json) | JSON、发布表和段落共用主体绑定与来源定位。型号、服务端点和制品各自持有字段，可沿声明查到比较对象、网关报价和权重分片的归属。 |
| [读者判例](../tests/fixtures/field_readings.tsv) | 23 个案例检查陌生词、部分可读集合、缺键和有依据的默认值。修订映射后对同批原件重建，并用同一读者核对结果。CLI 显示版本 `1`，采集清单和 SQLite 的格式标记也均为 `1`。 |

交接时已通过格式检查、Clippy 和 5 个集成测试。
从维护端备份解出的原件重新建库，与分支中的 SQLite 逐字节一致。

## 接下来做什么

1. 在一个 Markdown 样本里放入型号 A、B 的同名字段，以及代码块中的干扰数值，复现 B 的值被绑定到 A 的情况。先检查反向查询的原文位置，再修正章节范围。HTML 同步覆盖单列坏值时其他列仍可读的场景。[文档提取](../src/document.rs)
2. 修复身份解析，让列表与详情的读取顺序不影响结果。用 ModelScope 的 `466214` 与 Hugging Face 的 `Qwen/Qwen3-8B` 核对归属，并验证非空必需目录中所有 ID 都失配时会阻止交付。[提取入口](../src/extract.rs)
3. 其后依次复核首批 300 条限额零值的单位和适用条件，修复原件重算与跨批比较，补齐独立 SQLite 的查询和读权限验收。每项的原始失败场景和通过条件见[修复计划](repair-plan.md)。

## API 来源调研与接入状态

维护者此前确认手头有 Gemini、OpenAI、OpenRouter 和 Artificial Analysis 免费档授权。
交接时当前终端未发现这四家的常用密钥变量，采集器目前只发匿名 GET。
下表是接入计划，带凭据接口的可见型号和权限还需用相应项目账号实测。

| 优先级 | 来源 | 接入理由或启用条件 |
| --- | --- | --- |
| 先用已有授权 | Gemini、OpenAI | Gemini 可按型号取得描述、输入输出上限和支持的方法。OpenAI 可取得当前项目可见的 ID，再用官方规格页补齐字段。两者能直接填补首批的两个访问缺口。[Gemini Models](https://ai.google.dev/api/models) · [OpenAI Models](https://developers.openai.com/api/reference/resources/models/methods/list) |
| 首选新增 | Anthropic | 官方目录将型号、能力、输入输出上限和生命周期放在同一条记录中，适合交叉核对跨厂商字段。[Claude Models](https://platform.claude.com/docs/en/api/models/list) |
| 扩大样本时开 | Hugging Face Hub | 公开样本已匿名取得。免费只读 token 可提高请求额度，受限仓库还需由该账号取得访问权。[额度](https://huggingface.co/docs/hub/rate-limits) · [仓库权限](https://huggingface.co/docs/hub/models-gated) |
| 限授权用户内部研究 | Artificial Analysis | 免费 Data API 每个固定 24 小时窗口 100 次请求，可考察评测指标和性能口径。展示或引用按条款署名，对外分发包含原始指标的 SQLite 或 API 需另获授权。[数据说明](https://artificialanalysis.ai/data-api/docs) · [使用条款第 2 节](https://artificialanalysiscdn.com/legal/ProDataPlatformTerms.pdf) |
| 按覆盖缺口选择 | OpenRouter、fal、阿里云百炼、Cohere | OpenRouter 的公开目录和单型号端点可匿名读，账号偏好视图才需要 key。多媒体服务参数先取 fal 的公开接口描述。需比较国内地域报价或扩大检索模型样本时，再选百炼或 Cohere。[OpenRouter 账号视图](https://openrouter.ai/docs/api/api-reference/models/list-models-filtered-by-user-provider-preferences-privacy-settings-and-guardrails) · [fal](https://fal.ai/docs/platform-apis/v1/models) · [百炼](https://help.aliyun.com/zh/model-studio/list-models) · [Cohere](https://docs.cohere.com/reference/list-models) |

接入时由运行环境提供项目专用凭据，请求日志和采集清单只记录访问结果。
首个验收用例是同一来源在无凭据和有读取权限时均能留下可解释的采集状态。

## 恢复采集原件

公开分支含时间固定的事实目录、清单和样本盘点。
来源配置指定完整原件由维护者本地留存。
旧机器的 `~/.local/share/model-catalog/handoff/lmdb-2026-12-16.tar.xz` 是私下转交的原件包。
需要重跑文档提取或复核当时的原文时，将包复制到新检出的仓库的 `work/` 目录，并在仓库根目录执行以下命令。

```sh
sha256sum -c <<'SHA256'
e69387e46f56e3440bdc3b03ee2898ec36643d9e6fd98f24387e5b93f342a3f2  work/lmdb-2026-12-16.tar.xz
SHA256
tar -xJf work/lmdb-2026-12-16.tar.xz
cargo run --locked -- build --batch work/batches/phase1 --registry config/registry.json --output work/catalog.sqlite
cmp research/2026-12-02/catalog.sqlite work/catalog.sqlite
```

`work/batches/phase1` 对应正式的 37 个采集目标。
包中还保留两次各 35 个目标的前期采集、当时用于对照的 `work/replay.sqlite` 和原设计讨论的 Git 备份 `work/design-notes.bundle`。
再次在线采集时指定新的批次目录，上游内容和观察时间可能已变化。
