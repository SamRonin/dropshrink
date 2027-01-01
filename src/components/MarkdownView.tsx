import type { ReactNode } from 'react'
import { openUrl } from '@tauri-apps/plugin-opener'
import { AlertTriangle, Info, Lightbulb, OctagonAlert, ShieldAlert } from 'lucide-react'

type AlertKind = 'NOTE' | 'TIP' | 'IMPORTANT' | 'WARNING' | 'CAUTION'

const ALERT_STYLES: Record<
  AlertKind,
  { wrapper: string; label: string; icon: typeof Info; title: string }
> = {
  NOTE: {
    wrapper: 'border-sky-400/30 bg-sky-500/10 text-sky-200',
    label: 'text-sky-300',
    icon: Info,
    title: 'Note',
  },
  TIP: {
    wrapper: 'border-emerald-400/30 bg-emerald-500/10 text-emerald-200',
    label: 'text-emerald-300',
    icon: Lightbulb,
    title: 'Tip',
  },
  IMPORTANT: {
    wrapper: 'border-accent-400/30 bg-accent-500/10 text-accent-200',
    label: 'text-accent-300',
    icon: ShieldAlert,
    title: 'Important',
  },
  WARNING: {
    wrapper: 'border-amber-400/30 bg-amber-500/10 text-amber-200',
    label: 'text-amber-300',
    icon: AlertTriangle,
    title: 'Warning',
  },
  CAUTION: {
    wrapper: 'border-rose-400/30 bg-rose-500/10 text-rose-200',
    label: 'text-rose-300',
    icon: OctagonAlert,
    title: 'Caution',
  },
}

function isSafeHttpsUrl(raw: string): boolean {
  try {
    const parsed = new URL(raw)
    return parsed.protocol === 'https:'
  } catch {
    return false
  }
}

/**
 * Pure React inline Markdown parser (zero `dangerouslySetInnerHTML`, XSS-safe).
 * Supports `**bold**`, `*italic*`, `` `code` ``, and `[label](https://...)`.
 */
function renderInline(text: string, keyPrefix: string): ReactNode[] {
  const nodes: ReactNode[] = []
  const tokenRe =
    /(`[^`\n]+`|\*\*[^*\n]+?\*\*|\*[^*\n]+?\*|\[[^\]\n]+\]\(([^)\s]+)\))/g
  let lastIndex = 0
  let match: RegExpExecArray | null
  let idx = 0

  while ((match = tokenRe.exec(text)) !== null) {
    if (match.index > lastIndex) {
      nodes.push(text.slice(lastIndex, match.index))
    }
    const token = match[0]
    const key = `${keyPrefix}-${idx++}`
    if (token.startsWith('`') && token.endsWith('`')) {
      nodes.push(
        <code
          key={key}
          dir="ltr"
          className="rounded bg-overlay/[0.08] px-1 py-0.5 font-mono text-[11px] text-accent-200"
        >
          {token.slice(1, -1)}
        </code>,
      )
    } else if (token.startsWith('**') && token.endsWith('**')) {
      nodes.push(
        <strong key={key} className="font-semibold text-zinc-100">
          {renderInline(token.slice(2, -2), key)}
        </strong>,
      )
    } else if (token.startsWith('*') && token.endsWith('*')) {
      nodes.push(
        <em key={key} className="italic text-zinc-200">
          {renderInline(token.slice(1, -1), key)}
        </em>,
      )
    } else if (token.startsWith('[')) {
      const sep = token.indexOf('](')
      const label = token.slice(1, sep)
      const href = match[2] ?? ''
      if (isSafeHttpsUrl(href)) {
        nodes.push(
          <button
            key={key}
            type="button"
            onClick={() => void openUrl(href).catch(() => undefined)}
            className="inline font-medium text-accent-300 underline decoration-accent-400/50 underline-offset-2 hover:text-accent-200"
          >
            {label}
          </button>,
        )
      } else {
        nodes.push(label)
      }
    }
    lastIndex = match.index + token.length
  }

  if (lastIndex < text.length) {
    nodes.push(text.slice(lastIndex))
  }
  return nodes
}

export interface MarkdownViewProps {
  source: string
  className?: string
}

/**
 * Lightweight, dependency-free, XSS-safe Markdown renderer tailored for
 * concise in-app updater release notes (including GitHub alerts & RTL/LTR text).
 */
export function MarkdownView({ source, className }: MarkdownViewProps) {
  const lines = source.replace(/\r\n/g, '\n').split('\n')
  const blocks: ReactNode[] = []
  let i = 0

  while (i < lines.length) {
    const rawLine = lines[i]
    const trimmed = rawLine.trim()

    if (!trimmed) {
      i++
      continue
    }

    // Horizontal rule
    if (/^(-{3,}|\*{3,}|_{3,})$/.test(trimmed)) {
      blocks.push(<hr key={`hr-${i}`} className="my-2 border-overlay/[0.08]" />)
      i++
      continue
    }

    // Headings (#, ##, ###)
    const headingMatch = trimmed.match(/^(#{1,4})\s+(.+)$/)
    if (headingMatch) {
      const level = headingMatch[1].length
      const content = headingMatch[2]
      const cls =
        level === 1
          ? 'text-sm font-bold text-zinc-100 mt-2 first:mt-0'
          : level === 2
            ? 'text-[13px] font-semibold text-zinc-100 mt-2 first:mt-0'
            : 'text-xs font-semibold text-zinc-200 mt-1.5 first:mt-0'
      blocks.push(
        <p key={`h-${i}`} dir="auto" className={cls}>
          {renderInline(content, `h-${i}`)}
        </p>,
      )
      i++
      continue
    }

    // Blockquote / GitHub Alert
    if (trimmed.startsWith('>')) {
      const quoteLines: string[] = []
      const start = i
      while (i < lines.length && lines[i].trim().startsWith('>')) {
        quoteLines.push(lines[i].trim().replace(/^>\s?/, ''))
        i++
      }
      const alertMatch = quoteLines[0]?.match(/^\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]$/i)
      if (alertMatch) {
        const kind = alertMatch[1].toUpperCase() as AlertKind
        const style = ALERT_STYLES[kind]
        const Icon = style.icon
        const bodyLines = quoteLines.slice(1).filter((l) => l.length > 0)
        blocks.push(
          <div
            key={`alert-${start}`}
            dir="auto"
            className={`rounded-lg border px-3 py-2 text-xs leading-relaxed ${style.wrapper}`}
          >
            <div className="flex items-start gap-2">
              <Icon className={`mt-0.5 h-3.5 w-3.5 shrink-0 ${style.label}`} aria-hidden="true" />
              <div className="min-w-0 flex-1 space-y-1">
                {bodyLines.length > 0 ? (
                  bodyLines.map((line, bi) => (
                    <p key={bi}>{renderInline(line, `al-${start}-${bi}`)}</p>
                  ))
                ) : (
                  <p className={`font-semibold ${style.label}`}>{style.title}</p>
                )}
              </div>
            </div>
          </div>,
        )
      } else {
        blocks.push(
          <blockquote
            key={`q-${start}`}
            dir="auto"
            className="border-s-2 border-accent-400/50 ps-3 text-xs leading-relaxed text-zinc-300"
          >
            {quoteLines.filter(Boolean).map((line, bi) => (
              <p key={bi}>{renderInline(line, `q-${start}-${bi}`)}</p>
            ))}
          </blockquote>,
        )
      }
      continue
    }

    // Unordered list
    if (/^[-*+]\s+/.test(trimmed)) {
      const items: string[] = []
      const start = i
      while (i < lines.length && /^[-*+]\s+/.test(lines[i].trim())) {
        items.push(lines[i].trim().replace(/^[-*+]\s+/, ''))
        i++
      }
      blocks.push(
        <ul
          key={`ul-${start}`}
          className="list-disc space-y-1 ps-4 text-xs leading-relaxed text-zinc-300"
        >
          {items.map((item, li) => (
            <li key={li} dir="auto">
              {renderInline(item, `ul-${start}-${li}`)}
            </li>
          ))}
        </ul>,
      )
      continue
    }

    // Ordered list
    if (/^\d+\.\s+/.test(trimmed)) {
      const items: string[] = []
      const start = i
      while (i < lines.length && /^\d+\.\s+/.test(lines[i].trim())) {
        items.push(lines[i].trim().replace(/^\d+\.\s+/, ''))
        i++
      }
      blocks.push(
        <ol
          key={`ol-${start}`}
          className="list-decimal space-y-1 ps-4 text-xs leading-relaxed text-zinc-300"
        >
          {items.map((item, li) => (
            <li key={li} dir="auto">
              {renderInline(item, `ol-${start}-${li}`)}
            </li>
          ))}
        </ol>,
      )
      continue
    }

    // Paragraph (join consecutive plain lines)
    const paraLines: string[] = []
    const start = i
    while (
      i < lines.length &&
      lines[i].trim() !== '' &&
      !/^(#{1,4}\s+|>\s?|[-*+]\s+|\d+\.\s+|(-{3,}|\*{3,}|_{3,})$)/.test(lines[i].trim())
    ) {
      paraLines.push(lines[i].trim())
      i++
    }
    blocks.push(
      <p key={`p-${start}`} dir="auto" className="text-xs leading-relaxed text-zinc-300">
        {renderInline(paraLines.join(' '), `p-${start}`)}
      </p>,
    )
  }

  return (
    <div className={`space-y-2 break-words ${className ?? ''}`}>
      {blocks}
    </div>
  )
}
