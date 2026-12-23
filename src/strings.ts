function resolveZh() {
  const stored = globalThis.localStorage?.getItem('locale')
  if (stored === 'zh' || stored === 'en') return stored === 'zh'
  return navigator.language.toLowerCase().startsWith('zh')
}
export const zh = resolveZh()
export const t = (cn: string, en: string) => (zh ? cn : en)
export const mac = /Mac/.test(navigator.platform)
export const mod = mac ? '⌘' : 'Ctrl'
export const errorText = (err: unknown) => {
  switch (String(err)) {
    case 'format':
      return t('无法读取图片，请选择有效的 PNG 或 JPEG。', 'Choose a valid PNG or JPEG image.')
    case 'largeImage':
      return t(
        '图片过大，支持 64 MiB 以内、最多 6400 万像素的图片。',
        'Choose an image up to 64 MiB and 64 megapixels.',
      )
    case 'exists':
      return t('文件已存在，请使用新文件名。', 'File already exists. Choose a different name.')
    case 'tag':
      return t(
        '每条记录最多 16 个标签，每个标签最长 32 个字符。',
        'Use up to 16 tags per item and 32 characters per tag.',
      )
    case 'busy':
      return t(
        '正在处理其他操作，请稍后再试。',
        'Another operation is in progress. Try again shortly.',
      )
    case 'historyFull':
      return t(
        '截图已完成，图片超过历史容量上限，未记录。',
        'Capture complete. The image exceeds your history limit.',
      )
    case 'historyWrite':
      return t(
        '截图已完成，未能写入历史。请检查磁盘空间和系统密钥权限。',
        'Capture complete. History could not be saved. Check storage and key access.',
      )
    case 'storage':
      return t(
        '无法读写本地数据，请检查磁盘空间和系统密钥权限。',
        'Cannot access local data. Check free space and system key permissions.',
      )
    case 'noPins':
      return t('没有可恢复的最近关闭贴图。', 'No recently closed pins to restore.')
    case 'locked':
      return t('请先解锁贴图。', 'Unlock the pin first.')
    case 'folded':
      return t('请先展开贴图。', 'Expand the pin first.')
    case 'permission':
      return t(
        '请在系统设置的「隐私与安全性 → 屏幕与系统音频录制」允许 GlowSnip，必要时重启应用。',
        'Allow GlowSnip under System Settings → Privacy & Security → Screen Recording. Restart the app if needed.',
      )
    case 'settings':
      return t(
        '无法打开系统设置，请在隐私与安全性中打开屏幕录制。',
        'Open Screen Recording under Privacy & Security in System Settings.',
      )
    case 'invalid':
      return t(
        '此组合不受系统支持，请尝试其他按键。',
        'Unsupported shortcut. Try another combination.',
      )
    case 'shortcut':
      return t('快捷键不可用，请换一个组合。', 'Shortcut unavailable. Choose another key.')
    case 'window':
      return t('无法打开选区，请重试。', 'Cannot open the selection. Try again.')
    case 'copy':
      return t('无法写入剪贴板，请重试或保存文件。', 'Clipboard unavailable. Retry or save a file.')
    case 'save':
      return t('写入失败，请换一个位置。', 'Cannot write here. Choose a different location.')
    case 'ocr':
      return t('无法识别这段画面。', 'Cannot recognize text in this selection.')
    case 'empty':
      return t('请先框选一块画面。', 'Select an area first.')
    case 'output':
      return t(
        '无法按这个尺寸或格式导出。',
        'Cannot export at this size or format.',
      )
    case 'stale':
      return t('选区已经改变，请重试。', 'Selection changed. Please retry.')
    case 'accessibility':
      return t(
        '请在系统设置的「隐私与安全性 → 辅助功能」允许 GlowSnip，才能滚动其他窗口。',
        'Allow GlowSnip under System Settings → Privacy & Security → Accessibility to scroll other windows.',
      )
    case 'scroll':
      return t('无法继续拼接这段画面。', 'Cannot continue stitching this capture.')
    case 'large':
      return t('长图已达到尺寸上限。', 'The long capture reached its size limit.')
    case 'record':
      return t('无法完成本次录制。', 'Cannot finish this recording.')
    case 'drag':
      return t('无法拖出这张截图。', 'Cannot drag this capture out.')
    case 'link':
      return t('无法打开这个链接。', 'Cannot open this link.')
    case 'path':
      return t('无法打开这个路径。', 'Cannot open this path.')
    case 'microphone':
      return t(
        '请在系统设置的「隐私与安全性 → 麦克风」允许 GlowSnip，才能录制麦克风。',
        'Allow GlowSnip under System Settings → Privacy & Security → Microphone to record the microphone.',
      )
    case 'translate':
      return t('翻译没有完成。', 'Translation did not finish.')
    case 'login':
      return t('请先登录官方账号。', 'Sign in to the official account first.')
    case 'quota':
      return t(
        '积分不足。可购买积分，或改用自备服务。不会自动切换。',
        'Not enough credits. Buy credits or switch to your own service. The source will not change automatically.',
      )
    case 'banned':
      return t('这个账号已被停用。', 'This account is disabled.')
    case 'otp':
      return t('验证码不正确或已过期。', 'The verification code is wrong or expired.')
    case 'account':
      return t('账号或积分请求没有完成。', 'The account or credits request did not finish.')
    case 'aiSmall':
      return t(
        '选区太小，当前模型要求宽和高都大于 10 像素。',
        'The selection is too small. This model needs both sides larger than 10 pixels.',
      )
    case 'ai':
      return t('这次提问没有完成。', 'This question did not finish.')
    case 'aiUrl':
      return t(
        '请填写 https 地址。只有本机服务可以使用 http。',
        'Use an https address. Plain http is allowed only for a service on this machine.',
      )
    case 'stopped':
      return t('已停止生成。', 'Generation stopped.')
    case 'translateUrl':
      return t(
        '请填写 https 地址。只有本机服务可以使用 http。',
        'Use an https address. Plain http is allowed only for a service on this machine.',
      )
    case 'recordLarge':
      return t(
        '选区过大或过小，无法录制。',
        'The selection is too large or too small to record.',
      )
    case 'update':
      return t('无法检查新版本。', 'Cannot check for a new version.')
    case 'mcp':
      return t('无法启动本地插件接口。', 'Cannot start the local plugin interface.')
    case 'capture':
      return t(
        '屏幕捕获失败，请检查权限和显示器连接。',
        'Capture failed. Check permissions and connected displays.',
      )
    default:
      return t('操作未成功，请重试。', 'Could not complete the action. Please retry.')
  }
}
