## 1. 配置与证书

- [x] 1.1 在 lib.rs 增加实例配置和可注入的启动入口，测试默认 4997、随机端口、显式 443、非默认端口、DNS/IP 规范化、非法 URL、CRLF 和无效头值。
- [x] 1.2 复用 rcgen、pem、x509-parser 实现 SAN 生成与校验，用临时目录验证重启复用、缺 SAN、残缺或不匹配文件的报错及字节不变。
- [x] 1.3 用 reqwest 信任临时证书并将测试域名解析到回环随机端口，验证 TLS 主机名匹配成功，错误主机失败。自动化不写系统 hosts。

## 2. 对外地址

- [x] 2.1 在 http.rs 注入 origin，调整 Secret 文档和分页，验证默认与自定义地址下的版本、删除、恢复、还原和真实翻页，保留值内的 localhost 文本。
- [x] 2.2 在 assets.rs、keys.rs、certificates.rs 传递渲染地址，验证关联字段、删除和分页，保持公开端口接口及 IPC 调用兼容。
- [x] 2.3 在 oauth.rs 统一 challenge、instance discovery 及两个 OpenID 入口，覆盖默认与自定义租户、伪造 Host、转发头和输入 URL。

## 3. 托管身份

- [x] 3.1 在公开路由实现 MSI 头检查、查询解码、错误状态和令牌 JSON。覆盖默认和自定义头、缺失、错误、重复、版本缺失或错误、参数回显及身份选择器。
- [x] 3.2 以请求前后 Unix 秒各加 3600 为区间断言 expires_on 字符串。串联 401、MSI 和 Bearer 重试，验证身份头无法直接授权数据路由，回归 /token 和 OAuth v1/v2。
- [x] 3.3 为 Vault::set 和 HTTP 写入补充合法名、下划线、非 ASCII、1/127/128 字节测试，空名在存储层覆盖。

## 4. 联调与交付

- [x] 4.1 更新 docs/CONFIG.md 和 README 入口，列明 hosts、服务端与客户端变量、keytool、JVM 参数、证书轮换、端口权限、回环限制、禁止生产使用及清理步骤。
- [x] 4.2 执行 cargo fmt --all、cargo fmt --all -- --check、cargo test --locked -p akv-server、cargo test --locked 和 cargo clippy --locked -p akv-server --all-targets -- -D warnings。按仓库流程构建前端后回归 web-ui、桌面 IPC、旧库导入及已有 SDK 测试。
- [x] 4.3 用目标 Java 依赖在隔离环境执行设计中的 443 冒烟测试，验证读值、分页、错误头失败和默认配置回退，记录版本、修改文件、启动参数、测试结果及未验证项。
