import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "@/app/App";
import "@/index.css";

const container = document.getElementById("root");

if (!container) {
  throw new Error("未找到挂载节点 #root，无法启动 LanBridge 前端");
}

createRoot(container).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
