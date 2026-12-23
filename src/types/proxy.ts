/** 代理组（来自运行中 Mihomo 的 Controller `/proxies` 白名单字段） */
export interface ProxyGroupView {
  name: string;
  /** Mihomo 代理组类型：Selector / URLTest / Fallback / LoadBalance / Relay / Smart 等 */
  type: string;
  /** 当前选择的成员（Selector 为手动选择，自动组为核心自动选择结果） */
  now: string | null;
  /** 可选成员名列表 */
  all: string[];
  /** 是否支持手动切换（仅实测支持 PUT /proxies/{name} 的 Selector 组为 true） */
  selectable: boolean;
}

/** 节点基础信息：不含任何节点凭据字段；server / port 来自运行配置静态 proxies */
export interface ProxyNodeView {
  name: string;
  /** 节点协议类型（Http / Shadowsocks / Vmess 等） */
  type: string;
  /** 静态配置中的服务器地址；来自代理提供方或未配置时为 null */
  server: string | null;
  /** 静态配置中的端口；同上 */
  port: number | null;
  /** 最近一次成功延迟（毫秒）；未测试或最近一次失败为 null，不伪造 0 */
  delayMs: number | null;
  /** 核心报告的可用状态；未知为 null */
  alive: boolean | null;
  /** 是否支持 UDP（核心报告） */
  udp: boolean | null;
}

/** `get_mihomo_proxies` 返回值：运行中核心的真实代理组与节点 */
export interface MihomoProxiesView {
  /** 进程是否存活 */
  running: boolean;
  /** 是否已读取到真实代理数据；未运行 / 未就绪时为 false 且不返回任何条目 */
  ready: boolean;
  /** 核心运行模式（rule / global / direct），未就绪时为 null */
  mode: string | null;
  groups: ProxyGroupView[];
  nodes: ProxyNodeView[];
  /** 本次查询时间（Unix 毫秒） */
  updatedAtMs: number;
  /** 未运行 / 未就绪时的可读原因 */
  message: string | null;
}

/** 单节点延迟测试结果；失败时 ok=false 且 delayMs=null，不伪造 0 */
export interface ProxyDelayResult {
  name: string;
  ok: boolean;
  delayMs: number | null;
  /** 失败时的可读原因（已脱敏） */
  error: string | null;
  testedAtMs: number;
  /** 本次测速使用的目标 URL */
  url: string;
}

/** 批量延迟测试结果（results 顺序与请求的节点顺序一致） */
export interface ProxyDelayBatchResult {
  results: ProxyDelayResult[];
  url: string;
  timeoutMs: number;
  testedAtMs: number;
}
