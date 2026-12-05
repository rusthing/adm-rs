-- iec（Import/Export Center）→ ieh（Import Export Hub）：
-- 应用编码、桌面入口路径与简介同步；中文名保持「导入导出中心」。
update adm_app
   set code       = 'ieh',
       home_url   = '/ieh-web/',
       remark     = 'CSV/Excel/JSON 导入、导出与运行记录',
       updater_id = 0,
       update_ms  = 1796400000
 where code = 'iec';
