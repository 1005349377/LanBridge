/**
 * 实时连接监控类型（P4-004），与 Rust `models/connections.rs` 的序列化结构一一对应。
 * 数据全部来自运行中 Mihomo `GET /connections` 的白名单投影；不写入 SQLite，不保存历史。
 */

export interface ConnectionView {
  /** 核心连接 ID（用于关闭指定连接） */
  id: string;
  /** 传输层网络（`tcp` / `udp` 等，已小写） */
  network: string;
  /** 连接类型（`HTTP` / `Socks5` / `Tun` 等） */
  kind: string;
  /** 目标主机名（IP 连接时可能为空） */
  host: string;
  /** 嗅探到的域名（核心提供时非空） */
  sniffHost: string | null;
  destinationIp: string;
  destinationPort: number;
  sourceIp: string;
  sourcePort: number;
  /** 核心提供的进程名（未提供时为 null） */
  process: string | null;
  /** 核心提供的进程映像路径（未提供时为 null） */
  processPath: string | null;
  /** 命中规则类型（`Domain` / `IPCIDR` / `Match` 等） */
  rule: string;
  /** 命中规则的匹配内容 */
  rulePayload: string;
  /** Mihomo 顺序的代理链路：末端节点 → … → 命中策略组；直连为 `["DIRECT"]` */
  chains: string[];
  uploadBytes: number;
  downloadBytes: number;
  /** 连接开始时间（Unix 毫秒；核心返回的 `start` 无法解析时为 null） */
  startedAtMs: number | null;
  /** 连接开始时间原文（已脱敏截断） */
  startedAtText: string;
}

export interface ConnectionsState {
  /** 核心进程是否运行 */
  running: boolean;
  /** 是否成功读取到核心 `/connections`（false 时 `connections` 恒为空） */
  ready: boolean;
  connections: ConnectionView[];
  /** 核心自启动以来的累计上行字节数 */
  totalUploadBytes: number;
  /** 核心自启动以来的累计下行字节数 */
  totalDownloadBytes: number;
  /** 本次查询时间（Unix 毫秒） */
  updatedAtMs: number;
  /** 不可用 / 截断等可读说明 */
  message: string | null;
}
