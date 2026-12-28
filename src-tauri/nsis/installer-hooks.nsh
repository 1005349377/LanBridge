; LanBridge NSIS 生命周期钩子（P5-002）
;
; 安装 / 升级前（NSIS_HOOK_PREINSTALL）：
;   运行旧的已安装 lanbridge.exe --installer-cleanup：
;   - 触发运行中实例的命名退出事件，让其走正常退出流程（恢复系统代理、清理 TUN 覆写、停止核心）；
;   - 超时未退出则兜底结束同名的其它 lanbridge.exe 与同目录残留 mihomo.exe；
;   - 按系统代理状态文件恢复被接管的系统代理；
;   - 保留开机启动项（升级不改变用户的开机启动设置）。
;   单实例升级（未卸载直接覆盖安装）与修复安装都走这里；全新安装时 exe 不存在，直接跳过。
;
; 卸载前（NSIS_HOOK_PREUNINSTALL）：
;   运行 lanbridge.exe --installer-cleanup --purge-autostart：
;   - 同上停止运行中实例并恢复系统代理；
;   - 删除 HKCU Run 下的 LanBridge 值与任务管理器「启动应用」记录（StartupApproved\Run\LanBridge）。
;   另以 NSIS 原生指令兜底删除两项注册表值（即使 exe 缺失或清理失败也能清干净）。
;
; 卸载后（NSIS_HOOK_POSTUNINSTALL）：
;   - 非更新卸载（$UpdateMode <> 1）时清理安装器写入的安装位置与语言记录
;     （模板仅在勾选「删除应用数据」时清理；这里无论是否保留用户数据都清理注册表残留）。
;
; 用户数据保留策略沿用 Tauri 模板：交互卸载默认保留 %APPDATA%\com.lanbridge.desktop 与
; %LOCALAPPDATA%\com.lanbridge.desktop；勾选「删除应用数据」或静默参数 /DELETEAPPDATA 时一并删除。

Var LBCleanupExit

!macro NSIS_HOOK_PREINSTALL
  ${If} ${FileExists} "$INSTDIR\lanbridge.exe"
    ExecWait '"$INSTDIR\lanbridge.exe" --installer-cleanup --log-file "$TEMP\LanBridge-installer-cleanup.log"' $LBCleanupExit
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} ${FileExists} "$INSTDIR\lanbridge.exe"
    ExecWait '"$INSTDIR\lanbridge.exe" --installer-cleanup --purge-autostart --log-file "$TEMP\LanBridge-installer-cleanup.log"' $LBCleanupExit
  ${EndIf}
  ; 兜底：无论辅助进程是否可用，都移除开机启动项与任务管理器「启动应用」记录
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "LanBridge"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "LanBridge"
  DeleteRegKey /ifempty HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\LanBridge\LanBridge" ""
    DeleteRegValue HKCU "Software\LanBridge\LanBridge" "Installer Language"
    DeleteRegKey /ifempty HKCU "Software\LanBridge\LanBridge"
    DeleteRegKey /ifempty HKCU "Software\LanBridge"
  ${EndIf}
!macroend
