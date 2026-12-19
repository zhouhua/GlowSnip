import { useEffect, useState } from 'react'
import type { ScrollState } from './native'
import { t } from './strings'

type Props = {
  view: ScrollState
  running: boolean
  pause: () => void
  resume: (forward: boolean) => void
  step: (forward: boolean) => void
  apply: (forward: boolean, shift: number) => void
  undo: () => void
  finish: () => void
  save: (pdf: boolean) => void
  slices: () => void
  close: () => void
}

export function ScrollSheet({
  view,
  running,
  pause,
  resume,
  step,
  apply,
  undo,
  finish,
  save,
  slices,
  close,
}: Props) {
  const [shift, setShift] = useState(view.guess)
  useEffect(() => setShift(view.guess), [view.guess, view.phase])
  const axis =
    view.axis === 'x' ? t('横向', 'Horizontal') : view.axis === 'y' ? t('纵向', 'Vertical') : t('待定', 'Auto')
  return (
    <section
      className="scroll-sheet"
      role="dialog"
      aria-label={t('长截图', 'Scrolling capture')}
      onKeyDown={(e) => e.stopPropagation()}
      onPointerDown={(e) => e.stopPropagation()}
      onWheel={(e) => {
        e.stopPropagation()
        e.preventDefault()
        if (!running) step(e.deltaY >= 0)
      }}
    >
      <header>
        <h2>{t('长截图', 'Scrolling capture')}</h2>
        <button onClick={close}>{t('放弃', 'Discard')}</button>
      </header>
      <p>
        {view.width} × {view.height}
        {' · '}
        {axis}
        {' · '}
        {running
          ? t('正在滚动，按 Esc 暂停', 'Scrolling. Press Esc to pause.')
          : view.phase === 'unsure'
            ? t('接缝不确定，可逐段调整后再接上。', 'The seam is uncertain. Adjust it, then join.')
            : view.phase === 'still'
              ? t('没有新内容，已停在当前位置。', 'No new content. Stopped at the current position.')
              : t('已暂停。滚轮或按钮可以继续。', 'Paused. Use the wheel or a button to continue.')}
      </p>
      {view.phase === 'unsure' && !running && (
        <div className="scroll-nudge">
          <button onClick={() => setShift((n) => Math.max(1, n - 8))}>-8</button>
          <button onClick={() => setShift((n) => Math.max(1, n - 1))}>-1</button>
          <span>{shift}</span>
          <button onClick={() => setShift((n) => n + 1)}>+1</button>
          <button onClick={() => setShift((n) => n + 8)}>+8</button>
          <button disabled={shift < 1} onClick={() => apply(view.forward, shift)}>
            {t('接上', 'Join')}
          </button>
        </div>
      )}
      <footer>
        {running ? (
          <button onClick={pause}>{t('暂停', 'Pause')}</button>
        ) : (
          <>
            <button onClick={() => resume(true)}>{t('继续向下', 'Continue down')}</button>
            <button onClick={() => resume(false)}>{t('反向补截', 'Capture back')}</button>
          </>
        )}
        <button onClick={undo}>{t('撤销一段', 'Undo segment')}</button>
        {!running && (
          <>
            <button onClick={() => save(false)}>{t('保存', 'Save')}</button>
            <button onClick={() => save(true)}>{t('导出 PDF', 'Export PDF')}</button>
            <button onClick={slices}>{t('分段导出', 'Export slices')}</button>
          </>
        )}
        <button className="primary" onClick={finish}>
          {t('完成拼接', 'Use stitched image')}
        </button>
      </footer>
    </section>
  )
}
