import { useRef, type ReactNode } from 'react'
import { AnimatePresence, motion } from 'framer-motion'
import { X } from 'lucide-react'

import { useDialog } from '../hooks/useDialog'
import { useI18n } from '../i18n'

interface BottomSheetProps {
  id: string
  open: boolean
  title: string
  onClose: () => void
  footer?: ReactNode
  children: ReactNode
}

/**
 * Mobile-first bottom sheet (renders as a centered modal on desktop `sm:+`).
 * Integrates with `useDialog` so Escape, Android Back, and focus trap work
 * uniformly across every sheet and dialog.
 */
export function BottomSheet({
  id,
  open,
  title,
  onClose,
  footer,
  children,
}: BottomSheetProps) {
  const { t } = useI18n()
  const panelRef = useRef<HTMLDivElement>(null)

  useDialog({
    id,
    open,
    onClose,
    panelRef,
  })

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          className="fixed inset-0 z-50 flex items-end justify-center bg-black/70 sm:items-center sm:bg-black/60 sm:p-4 sm:backdrop-blur-sm"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.12 }}
          onClick={onClose}
        >
          <motion.div
            ref={panelRef}
            role="dialog"
            aria-modal="true"
            aria-labelledby={`${id}-title`}
            tabIndex={-1}
            className="panel flex max-h-[88dvh] w-full flex-col rounded-b-none rounded-t-3xl p-5 pb-[calc(env(safe-area-inset-bottom)+1.25rem)] outline-none sm:max-h-[calc(100dvh-2rem)] sm:max-w-md sm:rounded-2xl sm:p-6"
            initial={{ opacity: 0, y: 20 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: 14 }}
            transition={{ duration: 0.15, ease: 'easeOut' }}
            onClick={(event) => event.stopPropagation()}
          >
            <div className="mx-auto mb-3 h-1 w-10 shrink-0 rounded-full bg-overlay/15 sm:hidden" />
            <div className="flex shrink-0 items-center justify-between gap-2">
              <h2 id={`${id}-title`} className="text-base font-semibold text-zinc-100">
                {title}
              </h2>
              <button
                type="button"
                className="icon-btn"
                aria-label={t('common.close')}
                onClick={onClose}
              >
                <X className="h-4 w-4" aria-hidden="true" />
              </button>
            </div>
            <div className="mt-4 min-h-0 flex-1 overflow-y-auto px-1 -mx-1">{children}</div>
            {footer && <div className="mt-5 shrink-0">{footer}</div>}
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  )
}
