# 一期来源与字段普查

采样日期为 2026-11-30，使用匿名公开入口。
这是为确定采集范围和字段定义所做的首轮抽样。
表中数量分别以当次响应的原生对象为单位，后续正式批次需记录自己的范围和计数。

## 首批来源清单

| 来源及角色 | 本轮实际读取 | 进入一期采集的方式 |
| --- | --- | --- |
| models.dev，聚合型号与服务目录 | `models.json?type=all` 返回 200，顶层有 676 个型号键。默认 `api.json` 返回 200，顶层是 327 个提供方键，型号嵌在各提供方下。 | 将两个入口登记为不同的资源，保留查询参数、上游型号键和提供方原生 ID。按任务普查时显式记录 `type` 的选择。[型号目录](https://models.dev/models.json?type=all) · [提供方目录](https://models.dev/api.json) · [上游说明](https://github.com/anomalyco/models.dev#api) |
| OpenRouter、Vercel，服务网关目录 | OpenRouter 的 `?limit=2` 返回两条、`total_count=474` 和下一页。Vercel 的匿名目录返回 522 条服务。Qwen3-8B 的 OpenRouter 详情返回 200 和 `endpoints=[]`。 | 按网关、路由 ID、入口与观察时间保存模态、限额、计价项和显式仓库引用。记录实际读过的页。空端点列表描述当次返回。[OpenRouter 分页](https://openrouter.ai/api/v1/models?limit=2) · [Qwen 详情](https://openrouter.ai/api/v1/models/qwen/qwen3-8b/endpoints) · [Vercel](https://ai-gateway.vercel.sh/v1/models) |
| Hugging Face、ModelScope，作者仓库及镜像 | 两个入口都读到了 Qwen3-8B。HF 提供完整提交号，ModelScope 此次返回 `Data.Id=466214`、`Path=Qwen`、`Name=Qwen3-8B`、`Revision=master`。 | 仓库元数据、配置、模型卡和文件清单分别登记。按完整提交定位文件，移动引用附观察时间。有可核对的原文或正式引用时才确认跨平台身份。[HF 固定记录](https://huggingface.co/api/models/Qwen/Qwen3-8B/revision/b968826d9c46dd6066d109eabc6255188de91218) · [ModelScope 记录](https://modelscope.cn/api/v1/models/Qwen/Qwen3-8B) |
| Google、Z.AI，官方型号目录和文档索引 | Google 目录的 Markdown 返回 200，能读出音频、专用任务及历史型号的栏目和链接。普通静态 HTML 的这次提取没有得到型号链接。Z.AI 的索引同时有型号、指南和 API 入口。 | 先取官方可解析的表示，按“栏目、条目、链接目标”建候选。型号绑定在详情或有明确主语的条目上完成。[Google 目录](https://aistudio.google.com/docs/models.md) · [Z.AI 索引](https://docs.z.ai/llms.txt) |
| OpenAI、DeepMind、DeepSeek，发布发现 | 两个 RSS 入口分别返回 1,430 和 100 个新闻项。DeepSeek 更新日志和 V3.2 发布页均可读取，后者同页介绍 V3.2 与 Speciale，具体说明分属不同型号。 | 先记录发布者、GUID 或更新链接，再按目标选择详情。RSS 的发布日期属于新闻项，文中型号的发布时间要看具体措辞。[OpenAI RSS](https://openai.com/news/rss.xml) · [DeepMind RSS](https://deepmind.google/blog/rss.xml) · [DeepSeek 更新日志](https://api-docs.deepseek.com/updates/) · [发布原文](https://api-docs.deepseek.com/news/news251201/) |
| Qwen、OpenAI 等，带明确型号与比较项的发布博客 | Qwen3 的两张表列出层数、注意力头和上下文，标题、行头、列头共同确定含义。OpenAI 的 GPT‑4.1 博客同时有共享规格、分型号价格以及比较对象。 | 作为多型号语义提取的人工基准，保存陈述主体和数值的两个定位，独立复核错行、错列及比较对象。[Qwen3](https://qwenlm.github.io/blog/qwen3/) · [GPT-4.1](https://openai.com/index/gpt-4-1/) |
| Cohere、Google、OpenAI，原生接口与参数资料 | 固定版本的 Cohere OpenAPI 是 YAML，参数类型与具体型号允许的取值分别写在接口文件和型号文档。匿名实取 OpenAI 型号目录返回 401，Google 型号目录 API 返回 403。 | 以文档及开放规范补足接口字段。需要凭据的入口登记访问前提和当次状态，公开文档可独立采集。[Cohere 接口定义](https://github.com/cohere-ai/cohere-developer-experience/blob/9ee7f9fac2ed3c05bdf13c02660969a5547412bb/cohere-openapi.yaml#L15059-L15072) · [型号表](https://docs.cohere.com/docs/cohere-embed) · [Google 型号 API](https://ai.google.dev/api/models) · [OpenAI 型号目录](https://api.openai.com/v1/models) |

登记新来源时用“材料发布者、托管方、发现入口、详情入口、对象范围、表示格式、原生 ID 或版本、访问及留存范围、最近结果”这组信息。
同一个入口允许发布新闻和协议文档，同一家供应商也可以有多种不同来源角色。
源清单保存访问与使用依据，向下游交接时按实际可交付范围选择字段和引用。

## 从原始响应枚举字段

为发现预先没有想到的属性，我们另取一轮结构化响应，从每条原生记录遍历字段名，并统计 JSON 类型、键出现的记录数、非空记录数和样本分母。
结果有 **268 条“来源记录类型 × 原字段路径”**。同名字段在不同来源分别计数。[完整字段盘点 TSV](field-inventory.tsv)

| 记录类型 | 该轮取样分母 | 相对于单条原生记录的遍历范围 | 观察到的字段路径 |
| --- | ---: | --- | ---: |
| `hf_detail` | 17 | 下表相同的固定修订。根字段，以及 `cardData`、`config` 对象的直接子字段 | 52 |
| `modelscope_detail` | 2 | Qwen/Qwen3-8B 和 BAAI/bge-m3，各自 `Data` 对象的直接子字段 | 103 |
| `modelsdev_model` | 676 | `models.json?type=all` 中每个型号对象的根字段及 `modalities`、`limit` 的直接子字段 | 24 |
| `openrouter_service` | 50 | `/api/v1/models?limit=50` 返回的这一页，每条记录的根字段及 `architecture`、`pricing` 的直接子字段 | 36 |
| `vercel_service` | 522 | `/v1/models` 当次返回的每条记录的根字段及 `modalities`、`pricing` 的直接子字段 | 53 |

本轮结束于 04:40 UTC。数组按字段类型登记，未展开其中每个元素。
例如 OpenRouter 这 50 条服务均有 `knowledge_cutoff` 键，值全部为 `null`。
Vercel 的 `supported_parameters` 在 522 条中有 333 条提供非空值。
ModelScope 的 `AlreadyStar` 是来源交互状态。原字段盘点允许出现这类字段，晋升到模型词典需另有业务含义。
这些分母和路径深度只用于描述本次观测。[OpenRouter 采样页](https://openrouter.ai/api/v1/models?limit=50) · [Vercel 入口](https://ai-gateway.vercel.sh/v1/models) · [ModelScope 的 BGE 记录](https://modelscope.cn/api/v1/models/BAAI/bge-m3)

## 一个可复查的定量样本

本轮按文本、检索、视觉、音频、视频、机器人、时序预测、OCR 和遥感等用途挑选仓库。
对每个仓库先查询提交号，再请求 `https://huggingface.co/api/models/{repo_id}/revision/{revision}`，核对返回的 ID 和 SHA。
17 个仓库来自 15 个仓库命名空间，17 个固定修订的元数据请求均返回 200。
原生 `pipeline_tag` 有 12 种不同的非空值。
这组数据刻意选择不同用途，比例只适用于这 17 条响应。[逐行样本与响应摘要](hub-sample.tsv)

| API 原始路径 | 有非空值的响应 / 17 | 用途和局限 |
| --- | ---: | --- |
| `library_name`、`cardData.license`、`siblings` | 各 17 | 观察到库标签、许可编码及文件清单。许可码 `other` 需要继续查许可名称或正文。 |
| `pipeline_tag` | 16 | Prithvi 的响应省略此键。FAST 和 OpenVLA 均标为 `robotics`，制品角色须由作者资料确认。 |
| `safetensors.total` | 14 | 是托管方在对应仓库返回的统计量。参数总数、参与一次计算的激活参数、文件字节数应各自定义。 |
| `config.model_type` | 13 | 配置中观察到的类型可用于定位对应实现，不能据此补写缺失的任务或服务能力。 |
| `cardData.language` | 7 | 只统计卡片元数据中出现的非空值，缺值的 10 条没有提供可据此判断的语言集合。 |

TSV 中空单元格表示这个选定路径没有非空值，三个 `has_` 列按同一口径记 0/1。
每行带观察时间和这次响应的 SHA-256。
提交号固定仓库修订，Hub 生成的计数等响应信息仍可能变化。

**两个入口可能指向同一份原文。**
Qwen3-8B 的 HF 固定提交与 ModelScope 的 `master` 在这次抽样都返回 16,660 字节的 README，SHA-256 同为 `0f36caaff9c2516411a7738db384606263ba653c1e63e61d72f511606164d5a6`。
登记两次获取和各自版本，这些文字在判断字段共性时只贡献一份依据。
反过来，ModelScope 同一详情短时复取，整个响应摘要变化，抽查的型号、许可和版本字段值相同。[HF 原件](https://huggingface.co/Qwen/Qwen3-8B/raw/b968826d9c46dd6066d109eabc6255188de91218/README.md) · [ModelScope 原件](https://www.modelscope.cn/models/Qwen/Qwen3-8B/resolve/master/README.md)

## 从真实字段得到的候选词典

“通用”表示其他供应商或任务可以复用同一定义，每个型号只需要填写有依据、适用的项。
表中代码是拟议的字段名，原始字段和值仍保留。
同一字段是否可归一，先看主体、方向、单位和条件，再看名字。

| 元数据问题 | 观察到的原值或差异 | 一期建模建议 |
| --- | --- | --- |
| 如何识别模型、制品和发布者？ | HF 的 `id` 与 `sha` 定位仓库和修订，`cardData.base_model` 引用父型号。ModelScope 还有自己的数字 ID，网关另有服务路由 ID。 | 共用外部标识、发布者、版本、制品和关系的结构。仓库更新时间、发布博文日期、型号生效日期分别命名。[Qwen 固定对象](https://huggingface.co/api/models/Qwen/Qwen3-8B/revision/b968826d9c46dd6066d109eabc6255188de91218) |
| 做什么任务，输入输出是什么？ | FAST 的 `robotics` 是领域标签，作者说明其制品把动作序列编码为离散 token。Whisper 的托管标签是语音识别。网关还把输入与输出模态分列。 | 分开 `task`、`artifact_role`、`input_modality`、`output_modality`。一期词表容纳实见的文本、图像、音频、视频以及专用表示，保留平台原词和发布者的描述。[FAST 作者卡](https://huggingface.co/physical-intelligence/fast/blob/ec4d7aa71691cac0b8bed6942be45684db2110f4/README.md) · [OpenRouter 字段](https://openrouter.ai/docs/api/api-reference/endpoints/list-all-endpoints-for-a-model) |
| 结构和规模如何描述？ | Qwen 发布文区分 235B 总参数和 22B 激活参数。表里另列层数和 Q/KV 注意力头。Prithvi 的 `pretrained_cfg.embed_dim=1024` 是内部表示宽度。 | 按组件记录结构、层数、总参数、激活参数、精度及其来源，保留原始量级和近似措辞。内部宽度是架构属性。[Qwen 发布文](https://qwenlm.github.io/blog/qwen3/) · [Prithvi 配置](https://huggingface.co/ibm-nasa-geospatial/Prithvi-EO-2.0-300M/blob/9eb1b1102806593963daa333bcc491b1c6f8562f/config.json) |
| 长度和限制是什么口径？ | 同一 Qwen3-8B 修订的模型卡写原生 32,768 tokens、启用 YaRN 后 131,072。配置的 `max_position_embeddings` 是 40,960。Google 型号对象将输入与输出 token 限额分开。 | 分别记录原生上下文、按配置扩展的上下文、配置位置上限和服务输入／输出限额。每个值带计量对象及条件。[固定卡](https://huggingface.co/Qwen/Qwen3-8B/blob/b968826d9c46dd6066d109eabc6255188de91218/README.md) · [固定配置](https://huggingface.co/Qwen/Qwen3-8B/blob/b968826d9c46dd6066d109eabc6255188de91218/config.json) · [Google 定义](https://ai.google.dev/api/models) |
| 生成设置是默认、推荐还是允许？ | 两个作者的固定 `generation_config.json` 都给 `top_p=0.95`。Qwen3-8B 的 `temperature=0.6`，DeepSeek-V3.2 为 `1.0`。 | 可提议共用“制品生成配置默认值”，保留文件路径、组件和修订。另表述作者推荐设置与托管 API 的参数支持。[Qwen 配置](https://huggingface.co/Qwen/Qwen3-8B/blob/b968826d9c46dd6066d109eabc6255188de91218/generation_config.json) · [DeepSeek 配置](https://huggingface.co/deepseek-ai/DeepSeek-V3.2/blob/a7e62ac04ecb2c0a54d736dc46601c5606cf10a6/generation_config.json) |
| 哪种向量，维数能否选择？ | BGE-M3 作者表给 1024 维，并区分稠密、稀疏、多向量表示。Cohere Embed v4 服务支持 256、512、1024、1536 四种输出维数，默认 1536。它们与上文 Prithvi 的 1024 各有适用对象。 | 记录 `representation_kind`、制品的向量宽度、服务输出维数的默认和允许集合。接口 schema 中的整数类型只说明数据类型。[BGE-M3 作者卡](https://huggingface.co/BAAI/bge-m3/blob/5617a9f61b028005a4858fdac845db406aefb181/README.md) · [Cohere 型号表](https://docs.cohere.com/docs/cohere-embed) |
| 媒体信号或专业输入有什么结构？ | Whisper 输入预处理器采样率为 16,000 Hz，Stable Audio Open 1.0 声明输出为 44.1 kHz、双声道、最长 47 秒。Prithvi 输入波段依次为 B02、B03、B04、B05、B06、B07。 | 共用单位、方向、组件和数值形状。音频属性按输入或输出定义，遥感波段属于有序列表，视频帧与声道各有自己的维度。[Whisper 配置](https://huggingface.co/openai/whisper-large-v3/blob/06f233fe06e710322aca913c1bc4249a0d71fce1/preprocessor_config.json) · [Stable Audio 作者说明](https://stability-ai.github.io/stable-audio-open-demo/) · [Prithvi 配置](https://huggingface.co/ibm-nasa-geospatial/Prithvi-EO-2.0-300M/blob/9eb1b1102806593963daa333bcc491b1c6f8562f/config.json) |
| 许可、文件、库和访问状态能否共用？ | 同族 FLUX.1-schnell 与 dev 的任务均为 `text-to-image`，仓库许可码分别为 `apache-2.0` 和 `other`，后者另附许可名。Stable Audio 可读元数据或页面，同修订的 raw 请求却返回 401。 | 分开权重许可声明、代码许可、访问门槛、制品格式和支持的软件库。许可可保留外部条款名与链接，每种材料各记一次访问结果。[FLUX 作者发布表](https://github.com/black-forest-labs/flux/blob/802fb4713906133fcbd0d8dc5351620ca4773036/README.md) · [Stable Audio 固定页面](https://huggingface.co/stabilityai/stable-audio-open-1.0/blob/f21265c1e2710b3bd2386596943f0007f55f802e/README.md) |
| 供应商还会给什么专用字段？ | Wan2.1 同表给不同视频型号不同分辨率。openpi 的部分检查点限定特定机器人和任务。FAST 则明确给出 `vocab_size=2048`、`action_dim=null` 和 `time_horizon=null`。 | 以任务、型号、检查点或处理器为主体保留专用属性，明确区分缺键、显式空值和零。后续其他供应商能回答同一问题再扩适用范围。[Wan 原表](https://github.com/Wan-Video/Wan2.1/blob/9737cba9c1c3c4d04b33fcad41c111989865d315/README.md) · [openpi 原表](https://github.com/Physical-Intelligence/openpi/blob/76d1c8aed4fdd429f8f7addaf3a49159b7a9ad6f/README.md) · [FAST 配置](https://huggingface.co/physical-intelligence/fast/blob/ec4d7aa71691cac0b8bed6942be45684db2110f4/processor_config.json) |
| 平台价格和接口行为如何收录？ | GPT‑4.1 发布表区分输入、缓存输入、输出和综合示例价。网关也会按端点列定价和支持参数。 | 先保存平台、原路由、接口、计费对象、单位、时间及原始值。平台描述绑定具体服务，公开博文中的历史报价附发布时点。[发布表](https://openai.com/index/gpt-4-1/) · [网关端点](https://openrouter.ai/docs/api/api-reference/endpoints/list-all-endpoints-for-a-model) |
| 训练、语言和评测材料如何收录？ | Qwen3 博文分别描述该家族的多语能力与预训练语言范围。此次 models.dev 的 676 条型号中有 172 条 `benchmarks` 数组，OpenRouter 的 50 条服务中有 27 条 `benchmarks` 对象。 | 分别记录训练数据声明、支持语言声明和评测记录。评测先保留出处、指标、数据集、版本或测试条件，待口径对齐后才比较数值。[Qwen3 作者说明](https://qwenlm.github.io/blog/qwen3/) · [实见字段形态](field-inventory.tsv) |

## 受控词表从哪些值开始

| 词表 | 一期可验证的种子与映射边界 |
| --- | --- |
| 任务 | 从实见标签和作者卡整理生成、语音识别、图像分割、检索、重排、预测等任务。BGE 重排器在样本里的原词是 `text-classification`，确认这一个制品的检索角色需要作者说明，不能据此把来源中所有同名标签都改成重排。[原始标签](hub-sample.tsv) · [BGE 重排器作者卡](https://huggingface.co/BAAI/bge-reranker-v2-m3/blob/953dc6f6f85a1b2dbfca4c34a2796e7dde08d41e/README.md) |
| 模态、表示以及制品角色 | 输入与输出可以复用 text、image、audio、video 等规范词，但要保留方向。稠密向量、稀疏权重、动作 token 属于输出表示。模型权重、tokenizer 和预处理器属于制品角色。 |
| 许可标识 | 可核对的标准许可使用对应的 SPDX 代码并保留来源写法。遇到 `other` 同时保留许可名称、原链接和适用制品。[SPDX 许可标识](https://spdx.org/licenses/) |
| 值的性质 | 区分配置默认、作者推荐、明确允许的集合或范围、文档示例。目录中的 `temperature` 为布尔值时，核对其定义，和配置中数值型默认温度分别登记。 |

词表中的新标签先原样登记，只有已确认的等价意义才作为正式别名。
一期词表可以随样本增加，已使用的规范代码及含义可以由下游在 SQLite 中查阅。

## 下一批怎样补样

维持一组固定人工样本，用来检查曾经发生的错行、错主体、错误继承和漏字段。
另从覆盖表里选择仍为空的“发布者 × 任务 × 材料类型”，尤其补充托管平台以外的作者资料，以及仅有平台文档的服务。
字段清单逐项记录支持归一的独立出处、语义反例、缺失原因和本轮尚未读到的材料。
每批抓取前登记目标，字段评估另行固定人工标出的预期与禁止项。
临时追加的材料单列，避免事后只用成功响应计算覆盖。
