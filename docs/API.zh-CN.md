# AKV Studio HTTP 兼容矩阵

[使用指南](../rust/README.md) · [设计说明](PROJECT.zh-CN.md) · [验收证据](../rust/VALIDATION.md)

以原服务提交 `2fb4918` 的 80 条方法和路由为基线。动作列保留原名称，便于查阅历史。每行对应 [HTTP 回归](../rust/smoke.py) 中实际发出的成功请求。测试也覆盖部分失败路径与跨资源行为，未验证所有云端参数。

| 资源 | 本地实现及兼容边界 |
|---|---|
| OAuth | 模拟本机发现端点，固定 Bearer 令牌，JWKS 为空，不做真实身份验证 |
| Secrets | 同名产生新版本。列表仅含元数据，最多 25 项一页。备份只支持同一数据库还原 |
| Keys | RSA 2048、3072、4096。轮换策略可存取，无定时轮换。release 返回密封的本地公开信息，不提供远程证明或云端密钥释放 |
| Certificates | RSA 自签和导入，支持 PFX、PEM。签发在本地完成，pending 模拟轮询。颁发者、联系人和策略为本地记录 |
| 回收区 | 软删除、恢复和清除作用于全部版本。证书管理关联资源。未运行定时清除作业 |

接口默认地址为 `https://localhost:4997`。除公开端点外，携带 `Authorization: Bearer <GET /token 的纯文本响应>`。支持查询参数 `maxresults`、`$skiptoken` 和版本示例 `api-version=7.4`。只有新增的 [App Service 令牌接口](CONFIG.md#java-sdk) 要求 `api-version=2019-08-01`。

## [CertificatesController](../rust/vault/src/certificates.rs)

| 方法 | 路径 | 动作 | 鉴权 |
|---|---|---|---|
| POST | `/certificates/{name}/create` | CreateCertificate | Bearer |
| GET | `/certificates/{name}` | GetCertificate | Bearer |
| GET | `/certificates` | GetCertificates | Bearer |
| GET | `/certificates/{name}/pending` | GetPendingCertificate | Bearer |
| GET | `/certificates/{name}/completed` | GetCompletedCertificate | Bearer |
| POST | `/certificates/{name}/pending/merge` | MergeCertificates | Bearer |
| GET | `/certificates/{name}/policy` | GetCertificatePolicy | Bearer |
| PATCH | `/certificates/{name}/{version?}` | UpdateCertificate | Bearer |
| PATCH | `/certificates/{name}/policy` | UpdateCertificatePolicy | Bearer |
| POST | `/certificates/{name}/backup` | BackupCertificate | Bearer |
| POST | `/certificates/restore` | RestoreCertificate | Bearer |
| GET | `/certificates/{name}/versions` | GetCertificateVersions | Bearer |
| POST | `/certificates/{name}/import` | ImportCertificate | Bearer |
| DELETE | `/certificates/{name}` | DeleteCertificate | Bearer |
| GET | `/certificates/issuers/{name}` | GetCertificateIssuer | Bearer |
| PUT | `/certificates/issuers/{name}` | CreateCertificateIssuer | Bearer |
| DELETE | `/certificates/issuers/{name}` | DeleteIssuers | Bearer |
| PATCH | `/certificates/issuers/{name}` | UpdateCertificateIssuer | Bearer |
| PUT | `/certificates/contacts` | SetContacts | Bearer |
| DELETE | `/certificates/contacts` | DeleteContacts | Bearer |
| GET | `/certificates/contacts` | GetCertificateContacts | Bearer |
| GET | `/certificates/{name}/{version}` | GetCertificateByVersion | Bearer |

## [DeletedCertificatesController](../rust/vault/src/certificates.rs)

| 方法 | 路径 | 动作 | 鉴权 |
|---|---|---|---|
| GET | `/deletedcertificates` | GetDeletedCertificates | Bearer |
| GET | `/deletedcertificates/{name}` | GetDeletedCertificate | Bearer |
| GET | `/deletedcertificates/{name}/pending` | GetPendingDeletedCertificate | Bearer |
| POST | `/deletedcertificates/{name}/recover` | StartRecoveringCertificate | Bearer |
| POST | `/deletedcertificates/{name}/recover/pending` | GetPendingRecoveringCertificate | Bearer |
| DELETE | `/deletedcertificates/{name}` | PurgeCertificate | Bearer |

## [EmulatorController](../rust/vault/src/http.rs)

| 方法 | 路径 | 动作 | 鉴权 |
|---|---|---|---|
| GET | `/token` | GenerateStubToken | 公开 |
| GET | `/msi/token` | App Service Managed Identity | 仅检查 X-IDENTITY-HEADER，无需 Bearer |
| GET | `/` | Root | 公开 |

## [OAuthController](../rust/vault/src/oauth.rs)

| 方法 | 路径 | 动作 | 鉴权 |
|---|---|---|---|
| GET | `/common/discovery/instance` | InstanceDiscovery | 公开 |
| GET | `/{tenantId}/v2.0/.well-known/openid-configuration` | OpenIdConfiguration | 公开 |
| GET | `/{tenantId}/.well-known/openid-configuration` | OpenIdConfiguration | 公开 |
| POST | `/{tenantId}/oauth2/v2.0/token` | IssueToken | 公开 |
| POST | `/{tenantId}/oauth2/token` | IssueToken | 公开 |
| GET | `/{tenantId}/discovery/v2.0/keys` | JsonWebKeySet | 公开 |

## [DeletedKeysController](../rust/vault/src/keys.rs)

| 方法 | 路径 | 动作 | 鉴权 |
|---|---|---|---|
| GET | `/deletedkeys/{name}` | GetDeletedKey | Bearer |
| GET | `/deletedkeys` | GetDeletedKeys | Bearer |
| DELETE | `/deletedkeys/{name}` | PurgeDeletedKey | Bearer |
| POST | `/deletedkeys/{name}/recover` | RecoverDeletedKey | Bearer |

## [KeysController](../rust/vault/src/keys.rs)

| 方法 | 路径 | 动作 | 鉴权 |
|---|---|---|---|
| POST | `/keys/{name}/create` | CreateKey | Bearer |
| GET | `/keys/{name}/{version}` | GetKey | Bearer |
| GET | `/keys/{name}` | GetKey | Bearer |
| PATCH | `/keys/{name}/{version}` | UpdateKeyWithVersion | Bearer |
| PATCH | `/keys/{name}` | UpdateKeyWithoutVersion | Bearer |
| DELETE | `/keys/{name}` | DeleteKey | Bearer |
| GET | `/keys` | GetKeys | Bearer |
| GET | `/keys/{name}/versions` | GetKeyVersions | Bearer |
| POST | `/keys/{name}/{version}/encrypt` | Encrypt | Bearer |
| POST | `/keys/{name}/encrypt` | Encrypt | Bearer |
| POST | `/keys/{name}/{version}/decrypt` | Decrypt | Bearer |
| POST | `/keys/{name}/decrypt` | Decrypt | Bearer |
| POST | `/keys/{name}/backup` | BackupKey | Bearer |
| POST | `/keys/restore` | RestoreKey | Bearer |
| GET | `/keys/{name}/rotationpolicy` | GetKeyRotationPolicy | Bearer |
| PUT | `/keys/{name}/rotationpolicy` | UpdateKeyRotationPolicy | Bearer |
| POST | `/keys/{name}/{version}/release` | ReleaseKey | Bearer |
| PUT | `/keys/{name}` | ImportKey | Bearer |
| POST | `/keys/{name}/sign` | SignWithKey | Bearer |
| POST | `/keys/{name}/{version}/sign` | SignWithKey | Bearer |
| POST | `/keys/{name}/{version}/verify` | VerifyHash | Bearer |
| POST | `/keys/{name}/verify` | VerifyHash | Bearer |
| POST | `/keys/{name}/{version}/wrapkey` | WrapKey | Bearer |
| POST | `/keys/{name}/wrapkey` | WrapKey | Bearer |
| POST | `/keys/{name}/{version}/unwrapkey` | UnwrapKey | Bearer |
| POST | `/keys/{name}/unwrapkey` | UnwrapKey | Bearer |

## [RngController](../rust/vault/src/keys.rs)

| 方法 | 路径 | 动作 | 鉴权 |
|---|---|---|---|
| POST | `/rng` | GetRandomBytes | Bearer |

## [DeletedSecretsController](../rust/vault/src/http.rs)

| 方法 | 路径 | 动作 | 鉴权 |
|---|---|---|---|
| GET | `/deletedsecrets/{name}` | GetDeletedSecret | Bearer |
| GET | `/deletedsecrets` | GetDeletedSecrets | Bearer |
| DELETE | `/deletedsecrets/{name}` | PurgeDeletedSecret | Bearer |
| POST | `/deletedsecrets/{name}/recover` | RecoverDeletedSecret | Bearer |

## [SecretsController](../rust/vault/src/http.rs)

| 方法 | 路径 | 动作 | 鉴权 |
|---|---|---|---|
| PUT | `/secrets/{name}` | SetSecret | Bearer |
| GET | `/secrets/{name}/{version}` | GetSecret | Bearer |
| GET | `/secrets/{name}` | GetSecret | Bearer |
| PATCH | `/secrets/{name}/{version}` | UpdateSecret | Bearer |
| DELETE | `/secrets/{name}` | DeleteSecret | Bearer |
| POST | `/secrets/{name}/backup` | BackupSecret | Bearer |
| GET | `/secrets/{name}/versions` | GetSecretVersions | Bearer |
| GET | `/secrets` | GetSecrets | Bearer |
| POST | `/secrets/restore` | RestoreSecret | Bearer |
