export interface SharedCredentialBaseline {
  id: string
  version: string
}

/** 0/0 仅表示合法的“尚未创建”；字段缺失表示旧 adm，必须阻止写入。 */
export function sharedBaselineFromStatus(status: {
  sharedCredentialId?: string | null
  sharedCredentialVersion?: string | null
} | null | undefined): SharedCredentialBaseline | null {
  const id = status?.sharedCredentialId
  const version = status?.sharedCredentialVersion
  if (
    id === undefined ||
    id === null ||
    id === '' ||
    version === undefined ||
    version === null ||
    version === ''
  ) {
    return null
  }
  return { id: String(id), version: String(version) }
}

/** 旧 adm 未注册 shared-v2，混部/回滚时写入失败关闭。 */
export function sharedCredentialWritePath(appId: string): string {
  return `/adm/app/${encodeURIComponent(appId)}/access/shared-v2`
}
