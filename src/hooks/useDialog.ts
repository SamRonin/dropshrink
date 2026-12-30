import { useEffect, useRef, type RefObject } from 'react'

/** Shared LIFO dialog stack so Escape / Android Back closes only the topmost modal. */
const dialogStack: string[] = []

export function hasOpenDialog(): boolean {
  return dialogStack.length > 0
}

const FOCUSABLE_SELECTOR =
  'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])'

interface UseDialogOptions {
  id: string
  open: boolean
  onClose: () => void
  panelRef: RefObject<HTMLElement | null>
  /** When true, Escape / Android Back is intercepted without dismissing the dialog. */
  blockEscape?: boolean
}

export function useDialog({
  id,
  open,
  onClose,
  panelRef,
  blockEscape = false,
}: UseDialogOptions): void {
  const onCloseRef = useRef(onClose)
  const blockEscapeRef = useRef(blockEscape)

  useEffect(() => {
    onCloseRef.current = onClose
    blockEscapeRef.current = blockEscape
  }, [onClose, blockEscape])

  useEffect(() => {
    if (!open) return

    const previousFocus = document.activeElement as HTMLElement | null
    dialogStack.push(id)

    const raf = requestAnimationFrame(() => {
      panelRef.current?.focus({ preventScroll: true })
    })

    const onKeyDown = (event: KeyboardEvent) => {
      const top = dialogStack[dialogStack.length - 1]
      if (top !== id) return

      if (event.key === 'Escape') {
        event.preventDefault()
        event.stopPropagation()
        if (!blockEscapeRef.current) {
          onCloseRef.current()
        }
        return
      }

      if (event.key === 'Tab' && panelRef.current) {
        const focusable = Array.from(
          panelRef.current.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR),
        ).filter((el) => el.offsetParent !== null)
        if (focusable.length === 0) {
          event.preventDefault()
          panelRef.current.focus()
          return
        }
        const first = focusable[0]
        const last = focusable[focusable.length - 1]
        const active = document.activeElement as HTMLElement | null
        if (event.shiftKey) {
          if (active === first || active === panelRef.current || !panelRef.current.contains(active)) {
            event.preventDefault()
            last.focus()
          }
        } else if (active === last || !panelRef.current.contains(active)) {
          event.preventDefault()
          first.focus()
        }
      }
    }

    window.addEventListener('keydown', onKeyDown, true)
    return () => {
      cancelAnimationFrame(raf)
      window.removeEventListener('keydown', onKeyDown, true)
      const idx = dialogStack.lastIndexOf(id)
      if (idx !== -1) dialogStack.splice(idx, 1)
      if (previousFocus && typeof previousFocus.focus === 'function' && document.contains(previousFocus)) {
        previousFocus.focus({ preventScroll: true })
      }
    }
  }, [id, open, panelRef])
}
