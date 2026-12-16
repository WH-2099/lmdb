# 首批模型元数据采集记录

2026 年 12 月 2 日 06:29:38 至 06:29:53（北京时间），采集器按登记的 10 个来源入口处理了 37 个目标。
35 个成功，OpenAI 型号列表的匿名请求返回 HTTP 401，Google 需要凭据的型号 API 在本批标为未请求。
12 个必需目标全部成功。

## 来源和覆盖范围

| 来源入口 | 成功 / 计划 | 本批实际覆盖 |
| --- | ---: | --- |
| Hugging Face | 26 / 26 | 15 个作者命名空间的 17 个固定版本仓库，以及选定的模型卡、配置、预处理器和权重索引。16 个仓库给出任务标签，涉及 12 类任务。 |
| ModelScope | 2 / 2 | Qwen3-8B 的仓库详情及模型卡。 |
| models.dev | 1 / 1 | 本次响应中的全部 685 个型号条目。 |
| Vercel AI Gateway | 1 / 1 | 本次响应中的 520 个服务条目。 |
| OpenRouter | 1 / 1 | 公开目录前 50 个服务条目。 |
| Qwen | 1 / 1 | Qwen3 发布文章中的两行架构数据。 |
| OpenAI | 1 / 2 | GPT-4.1 发布文章中的一段说明和三行价格。型号列表返回 401。 |
| Cohere | 1 / 1 | Embed 目录中两款型号的规格行。 |
| Google AI Studio | 1 / 1 | 公开目录中两款型号各自标注的 API 代码。 |
| Google 型号 API | 0 / 1 | 清单保留了访问前提和未请求状态。 |

库中有 729 个带命名空间的型号身份、570 个服务身份和 11 个制品身份。
同一产品在多个目录出现时可能有多个身份，总数不能用来估算市场上有多少款模型。
35 份成功响应对应 34 份不同内容。
Hugging Face 与 ModelScope 上的 Qwen3-8B 模型卡字节相同，两个入口各自的地址和取得时间都有记录。

## 从样本里看出的字段

10,206 条字段观察中，8,538 条具有已知值，1,617 条缺键，51 条是来源显式给出的空值。
按采集目标和原路径计，共观察到 2,104 个不同组合，包含权重索引等文件的内部键。
去掉具体目标，按解析规则和原路径计有 1,398 个组合。
本版词典收录 30 个有明确定义的字段，以及 7 个模态、12 个任务和 6 个波段词条。

| 建模判断 | 样本依据和处理方式 |
| --- | --- |
| 跨来源共用 | models.dev、OpenRouter、Vercel 都给出输入模态、输出模态和服务或目录声明的上下文上限。输入模态有 1,255 条已知观察，声明的上下文上限有 1,212 条，每条都保留来源及其主体。 |
| 相同单位、不同条件 | Qwen3-8B 模型卡写明原生上下文为 32,768 tokens，启用 YaRN 后为 131,072 tokens。两项分别绑定型号与适用条件。生成配置的温度和服务是否允许调温也各有字段。 |
| 特定任务的参数 | Whisper 预处理器声明采样率 16,000 Hz，Prithvi 预处理器给出从 B02 到 B07 的六个有序波段。FAST 处理器给出动作词表大小 2,048，动作维数显式为空。每个值归到相应制品。 |
| 待补证据 | models.dev 的 685 条记录都包含布尔字段 `/reasoning`。原路径和形态可查。把它提升为共用字段，还需要核对其他来源中“支持推理”的适用条件。 |

跨来源登记词条时，原词、来源和路径共同决定映射。
在对照词典中移除 PDF 输入映射，再重算同一批原件，models.dev 有 131 项、Vercel 有 189 项的 `pdf` 保留为陌生值。
加入经核对的映射后，这 320 项全部可读，请求时间和原件摘要一致。[models.dev 目录定义](https://github.com/anomalyco/models.dev#api-reference) · [Vercel 型号页](https://vercel.com/ai-gateway/models/alibaba/qwen3.5-flash)

## 型号归属

| 原始材料 | 从交付库反查的结果 |
| --- | --- |
| OpenAI 发布文章 | 同一段的上下文声明对应 GPT-4.1、mini、nano 三款型号，GPT-4o 和 GPT-4o mini 在该段的角色为比较对象。三行输入价格分别归属于各自行头的型号。[原文](https://openai.com/index/gpt-4-1/) |
| Cohere 目录 | `embed-english-v3.0` 的输出维数为 1,024，`embed-english-light-v3.0` 为 384，二者的输入上限均为 512 tokens。把两行维数互换会触发归属检查。[规格表](https://docs.cohere.com/docs/cohere-embed) |
| Google 公开目录 | `gemini-4-carbon` 和 `gemini-4-neon` 分别绑定到各自型号条目的 API 代码行。[型号目录](https://aistudio.google.com/docs/models.md) |
| Qwen 仓库 | Hugging Face 名称 `Qwen/Qwen3-8B` 和 ModelScope 数字 ID `466214` 指向同一主体。仓库声明的基础模型和权重索引所列的五个分片分别建有关系。[作者模型卡](https://huggingface.co/Qwen/Qwen3-8B/blob/b968826d9c46dd6066d109eabc6255188de91218/README.md) · [ModelScope 仓库](https://modelscope.cn/models/Qwen/Qwen3-8B) |

## 交付与复核

| 项目 | 本批结果 |
| --- | --- |
| SQLite 文件 | `work/catalog.sqlite`，4,603,904 字节，格式主版本 1 |
| 文件 SHA-256 | `acfdab453a655e23f8c8c976e9c37da37a5c4bcf6d7f62bb3f54345b04321be1` |
| 采集清单 SHA-256 | `ca8b6c4fb6656556cd296f1516e541b740dfba0afda3c9afd9416193cb554ca4` |
| 采集配置 SHA-256 | `93aa8dc54c575bb9c3e314f1f0740e3ba95554d6dca77b84f31b4ea85e401683` |
| 建库词典 SHA-256 | `d1e05124825fcd77508eeb1e3ed37c4f9fc2ace22e527a079f469dc25028d17f` |

建库核对了 20 项预期归属和 11 项禁止归属。
将 SQLite 单独复制到空目录后，完整性、外键和表列说明均通过检查，并可用示例 SQL 查型号、反查原文、读取字段词典。
字段测试覆盖 23 个判例，分别核对原词尚未登记和补充映射后的读取结果。[字段判例](../tests/fixtures/field_readings.tsv)
跨批次查询在相同副本上返回零项，在有意改变早期样本的副本上分别检出了新增路径、已有路径改型和新增原词。

本批的[采集清单](../research/2026-12-02/batch.json)和[SQLite 目录](../research/2026-12-02/catalog.sqlite)随分支保存。
维护者按[开发交接](handoff.md#恢复采集原件)将原件恢复到 `work/batches/phase1/` 后，可用本次配置离线重建并核对上表的 SHA-256。

```sh
target/debug/model-catalog build --batch work/batches/phase1 --registry config/registry.json --output work/catalog.sqlite
target/debug/model-catalog verify --catalog work/catalog.sqlite
```
