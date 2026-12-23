import { useEffect, useRef, useState } from 'react'
import { native, type OcrLine, type ScanCode } from './native'
import { OcrSheet } from './OcrSheet'
import { TranslateSheet } from './TranslateSheet'
import { AiSheet, type AiTurn } from './AiSheet'
import { t, errorText } from './strings'

type Mode = 'ocr' | 'translate' | 'ai'
type Props = {
  id: number
  revision: number
  mode: Mode
  close: () => void
}

export function PinSmart({ id, revision, mode, close }: Props) {
  const [notice, setNotice] = useState('')
  const [error, setError] = useState('')
  const [ocr, setOcr] = useState<OcrLine[] | null>(mode === 'ocr' ? [] : null)
  const [ocrText, setOcrText] = useState('')
  const [ocrBusy, setOcrBusy] = useState(mode === 'ocr')
  const [codes, setCodes] = useState<ScanCode[]>([])
  const [translateUrl, setTranslateUrl] = useState('')
  const [translateFrom, setTranslateFrom] = useState('auto')
  const [translateTo, setTranslateTo] = useState('zh')
  const [translateKey, setTranslateKey] = useState('')
  const [translateKeySet, setTranslateKeySet] = useState(false)
  const [translateProfiles, setTranslateProfiles] = useState<
    { id: string; name: string; url: string; has_key: boolean }[]
  >([])
  const [translateActive, setTranslateActive] = useState('')
  const [translateSource, setTranslateSource] = useState('')
  const [translateOut, setTranslateOut] = useState('')
  const [translateRev, setTranslateRev] = useState(-1)
  const [translateBusy, setTranslateBusy] = useState(false)
  const [translateConfirm, setTranslateConfirm] = useState(false)
  const [officialOrigin, setOfficialOrigin] = useState('')
  const [bilingual, setBilingual] = useState(false)
  const [aiUrl, setAiUrl] = useState('')
  const [aiModel, setAiModel] = useState('')
  const [aiProfiles, setAiProfiles] = useState<
    { id: string; name: string; url: string; model: string; has_key: boolean }[]
  >([])
  const [aiActive, setAiActive] = useState('')
  const [aiKey, setAiKey] = useState('')
  const [aiKeySet, setAiKeySet] = useState(false)
  const [aiPrompt, setAiPrompt] = useState('')
  const [aiTurns, setAiTurns] = useState<AiTurn[]>([])
  const [aiDraft, setAiDraft] = useState('')
  const [aiBusy, setAiBusy] = useState(false)
  const [aiTemp, setAiTemp] = useState(false)
  const [aiSession, setAiSession] = useState<number | null>(null)
  const [aiConfirm, setAiConfirm] = useState(false)
  const [aiPending, setAiPending] = useState<{ prompt: string; regenerate: boolean }>()
  const aiToken = useRef(0)

  useEffect(() => {
    if (!notice) return
    const timer = setTimeout(() => setNotice(''), 1500)
    return () => clearTimeout(timer)
  }, [notice])

  useEffect(() => {
    if (mode !== 'ocr') return
    let stop = false
    setOcrBusy(true)
    void Promise.all([
      native.recognize('pin', id, revision),
      native.scanCodes('pin', id, revision).catch(() => []),
    ])
      .then(([lines, found]) => {
        if (stop) return
        setOcr(lines)
        setOcrText(lines.map((line) => line.text).join('\n'))
        setCodes(found)
      })
      .catch((e) => {
        if (!stop) setError(errorText(e))
      })
      .finally(() => {
        if (!stop) setOcrBusy(false)
      })
    return () => {
      stop = true
    }
  }, [mode, id, revision])

  useEffect(() => {
    if (mode !== 'translate') return
    void native
      .translateConfig()
      .then((config) => {
        setOfficialOrigin(config.origin || '')
        setTranslateUrl(config.url)
        setTranslateFrom(config.source || 'auto')
        setTranslateTo(config.target || 'zh')
        setTranslateKeySet(config.has_key)
        setTranslateProfiles(config.profiles ?? [])
        setTranslateActive(config.active ?? '')
      })
      .catch((e) => {
        if (String(e) !== 'denied') setError(errorText(e))
      })
  }, [mode])

  useEffect(() => {
    if (mode !== 'ai') return
    void native
      .aiConfig()
      .then((config) => {
        setOfficialOrigin(config.origin || '')
        setAiUrl(config.url)
        setAiModel(config.model)
        setAiKeySet(config.has_key)
        setAiProfiles(config.profiles ?? [])
        setAiActive(config.active ?? '')
      })
      .catch((e) => {
        if (String(e) !== 'denied') setError(errorText(e))
      })
  }, [mode])

  async function copyRecognized(text: string) {
    try {
      await native.copyText(text)
      setNotice(t('已复制文字', 'Text copied'))
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    }
  }
  async function saveTranslate() {
    try {
      await native.translateSave(
        translateUrl,
        translateFrom,
        translateTo,
        translateKey ? translateKey : null,
      )
      if (translateKey) setTranslateKeySet(true)
      setTranslateKey('')
      setNotice(t('已保存翻译设置', 'Translation settings saved'))
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    }
  }
  async function runTranslate() {
    if (translateBusy) return
    if (translateRev === revision && translateOut) return
    try {
      const status = await native.accountStatus()
      const official = Boolean(status.origin) && (translateUrl === status.origin || translateUrl.startsWith(status.origin + '/'))
      if (official) {
        if (!status.logged_in) {
          setError(errorText('login'))
          return
        }
        if (!localStorage.getItem('glowsnip.translate.official.warned')) {
          setTranslateConfirm(true)
          return
        }
      }
    } catch (e) {
      if (String(e) !== 'denied') {
        setError(errorText(e))
        return
      }
    }
    setTranslateBusy(true)
    setError('')
    try {
      await native.translateSave(
        translateUrl,
        translateFrom,
        translateTo,
        translateKey ? translateKey : null,
      )
      const result = await native.translateText('pin', id, revision)
      setTranslateSource(result.source)
      setTranslateOut(result.translated)
      setTranslateRev(revision)
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    } finally {
      setTranslateBusy(false)
    }
  }
  async function outputTranslate(asPin: boolean) {
    if (!translateOut || translateRev !== revision || translateBusy) return
    setTranslateBusy(true)
    try {
      await native.translateOutput('pin', id, revision, translateOut, asPin)
      setNotice(
        asPin ? t('已贴出译图', 'Translated image pinned') : t('已保存译图', 'Translated image saved'),
      )
    } catch (e) {
      if (String(e) !== 'denied' && String(e) !== 'dismissed') setError(errorText(e))
    } finally {
      setTranslateBusy(false)
    }
  }
  async function saveAi() {
    try {
      await native.aiSave(aiUrl, aiModel, aiKey ? aiKey : null)
      if (aiKey) setAiKeySet(true)
      setAiKey('')
      setNotice(t('已保存 AI 设置', 'AI settings saved'))
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    }
  }
  async function testAi() {
    try {
      await native.aiSave(aiUrl, aiModel, aiKey ? aiKey : null)
      await native.aiTest()
      setNotice(t('服务已响应', 'The service responded'))
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    }
  }
  async function applyAiConfig() {
    const config = await native.aiConfig()
    setOfficialOrigin(config.origin || officialOrigin)
    setAiUrl(config.url)
    setAiModel(config.model)
    setAiKeySet(config.has_key)
    setAiProfiles(config.profiles ?? [])
    setAiActive(config.active ?? '')
    setAiKey('')
  }
  async function selectAi(id: string) {
    if (!id) return
    try {
      await native.aiSave(aiUrl, aiModel, aiKey ? aiKey : null)
      await native.aiSelect(id)
      await applyAiConfig()
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    }
  }
  async function addAi() {
    try {
      await native.aiSave(aiUrl, aiModel, aiKey ? aiKey : null)
      await native.aiAdd(t('配置', 'Profile') + ' ' + ((aiProfiles.length || 0) + 1))
      await applyAiConfig()
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    }
  }
  async function removeAi() {
    if (!aiActive) return
    try {
      await native.aiRemove(aiActive)
      await applyAiConfig()
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    }
  }
  function hostOf(url: string) {
    try {
      return new URL(url).host
    } catch {
      return url
    }
  }
  async function askAi(prompt: string, regenerate = false) {
    const text = prompt.trim()
    if (aiBusy || !text) return
    try {
      const status = await native.accountStatus()
      const official = Boolean(status.origin) && (aiUrl === status.origin || aiUrl.startsWith(status.origin + '/'))
      if (official && !status.logged_in) {
        setError(errorText('login'))
        return
      }
      if (official && !localStorage.getItem('glowsnip.ai.official.warned')) {
        setAiPending({ prompt: text, regenerate })
        setAiConfirm(true)
        return
      }
    } catch (e) {
      if (String(e) !== 'denied') {
        setError(errorText(e))
        return
      }
    }
    if (!localStorage.getItem('glowsnip.ai.warned') && !localStorage.getItem('glowsnip.ai.official.warned')) {
      setAiPending({ prompt: text, regenerate })
      setAiConfirm(true)
      return
    }
    const token = Date.now()
    aiToken.current = token
    setAiBusy(true)
    setAiDraft('')
    setError('')
    setAiPrompt('')
    let stop = () => {}
    try {
      await native.aiSave(aiUrl, aiModel, aiKey ? aiKey : null)
      const unlisten = await native.onAiDelta((got, delta) => {
        if (got === token) setAiDraft((prev) => prev + delta)
      })
      stop = unlisten
      const answer = await native.aiAsk('pin', id, revision, text, aiSession, aiTemp, token, regenerate)
      if (aiToken.current !== token) return
      setAiSession(answer.session)
      setAiTurns((prev) => {
        const base = regenerate ? prev.slice(0, -2) : prev
        return [...base, { role: 'user', text }, { role: 'assistant', text: answer.text }]
      })
      setAiDraft('')
    } catch (e) {
      if (String(e) !== 'denied' && String(e) !== 'stopped') setError(errorText(e))
    } finally {
      stop()
      setAiBusy(false)
    }
  }
  async function closeAi() {
    if (aiTemp && aiSession) await native.aiDelete(aiSession).catch(() => {})
    close()
  }

  return (
    <>
      {mode === 'ocr' && ocr && (
        <OcrSheet
          text={ocrText}
          line={null}
          busy={ocrBusy}
          lines={ocr}
          codes={codes}
          change={setOcrText}
          copy={(text) => void copyRecognized(text)}
          saveTable={(rows) =>
            void native.saveTable(rows).catch((e) => {
              if (String(e) !== 'denied' && String(e) !== 'dismissed') setError(errorText(e))
            })
          }
          saveText={(text, markdown) =>
            void native.saveText(text, markdown).catch((e) => {
              if (String(e) !== 'denied' && String(e) !== 'dismissed') setError(errorText(e))
            })
          }
          close={close}
        />
      )}
      {mode === 'translate' && (
        <TranslateSheet
          url={translateUrl}
          origin={officialOrigin}
          sourceLang={translateFrom}
          targetLang={translateTo}
          keySet={translateKeySet}
          apiKey={translateKey}
          sourceText={translateSource}
          translated={translateOut}
          bilingual={bilingual}
          busy={translateBusy}
          ready={!!translateOut && translateRev === revision}
          profiles={translateProfiles}
          active={translateActive}
          select={(id) => {
            void native
              .translateSelect(id)
              .then(() => native.translateConfig())
              .then((config) => {
                setOfficialOrigin(config.origin || officialOrigin)
                setTranslateUrl(config.url)
                setTranslateFrom(config.source || 'auto')
                setTranslateTo(config.target || 'zh')
                setTranslateKeySet(config.has_key)
                setTranslateProfiles(config.profiles ?? [])
                setTranslateActive(config.active ?? '')
                setTranslateKey('')
                setTranslateOut('')
              })
              .catch((e) => setError(errorText(e)))
          }}
          add={() => {
            void native
              .translateAdd(t('配置', 'Profile') + ' ' + ((translateProfiles.length || 0) + 1))
              .then(() => native.translateConfig())
              .then((config) => {
                setTranslateUrl(config.url)
                setTranslateProfiles(config.profiles ?? [])
                setTranslateActive(config.active ?? '')
                setTranslateKeySet(config.has_key)
                setTranslateKey('')
              })
              .catch((e) => setError(errorText(e)))
          }}
          remove={() => {
            if (!translateActive) return
            void native
              .translateRemove(translateActive)
              .then(() => native.translateConfig())
              .then((config) => {
                setTranslateUrl(config.url)
                setTranslateProfiles(config.profiles ?? [])
                setTranslateActive(config.active ?? '')
                setTranslateKeySet(config.has_key)
                setTranslateKey('')
              })
              .catch((e) => setError(errorText(e)))
          }}
          setUrl={setTranslateUrl}
          setSourceLang={(lang) => {
            setTranslateFrom(lang)
            setTranslateOut('')
          }}
          setTargetLang={(lang) => {
            setTranslateTo(lang)
            setTranslateOut('')
          }}
          setApiKey={setTranslateKey}
          setBilingual={setBilingual}
          save={() => void saveTranslate()}
          run={() => void runTranslate()}
          copy={() => void copyRecognized(translateOut)}
          saveBitmap={() => void outputTranslate(false)}
          pinBitmap={() => void outputTranslate(true)}
          close={close}
          confirm={translateConfirm}
          accept={() => {
            localStorage.setItem('glowsnip.translate.official.warned', '1')
            setTranslateConfirm(false)
            void runTranslate()
          }}
        />
      )}
      {mode === 'ai' && (
        <AiSheet
          url={aiUrl}
          origin={officialOrigin}
          model={aiModel}
          keySet={aiKeySet}
          apiKey={aiKey}
          prompt={aiPrompt}
          turns={aiTurns}
          draft={aiDraft}
          busy={aiBusy}
          temporary={aiTemp}
          confirm={aiConfirm}
          host={hostOf(aiUrl)}
          profiles={aiProfiles}
          active={aiActive}
          select={(id) => void selectAi(id)}
          add={() => void addAi()}
          remove={() => void removeAi()}
          setUrl={setAiUrl}
          setModel={setAiModel}
          setApiKey={setAiKey}
          setPrompt={setAiPrompt}
          setTemporary={setAiTemp}
          save={() => void saveAi()}
          test={() => void testAi()}
          ask={(prompt, regenerate) => void askAi(prompt, regenerate)}
          stop={() => void native.aiStop()}
          copy={(text) => void copyRecognized(text)}
          accept={() => {
            localStorage.setItem('glowsnip.ai.warned', '1')
            localStorage.setItem('glowsnip.ai.official.warned', '1')
            setAiConfirm(false)
            if (aiPending) void askAi(aiPending.prompt, aiPending.regenerate)
            setAiPending(undefined)
          }}
          close={() => void closeAi()}
        />
      )}
      {notice && <span role="status">{notice}</span>}
      {error && (
        <div role="alert" className="hint">
          {error}
        </div>
      )}
    </>
  )
}
