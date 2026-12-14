import { useEffect, useState } from "react"
import { Check as CheckIcon, Copy as CopyIcon } from "lucide-react"

import { Button } from "@/components/ui/button"

/**
 * Copy affordance for non-secret metadata (paths and identifiers only).
 * Never used for secret values: those go through the masked reveal/copy
 * controls with confirmation and autoclear.
 *
 * The value stays visible at all times — copy never replaces or
 * truncates it. Owns its copied state and screen-reader announcement.
 */
export function CopyValue({ value, label }: { value: string; label: string }) {
  const [copied, setCopied] = useState(false)
  useEffect(() => {
    if (!copied) return
    const timer = setTimeout(() => setCopied(false), 2000)
    return () => clearTimeout(timer)
  }, [copied])
  return (
    <span className="inline-flex max-w-full items-start gap-1">
      <span className="min-w-0 flex-1 font-mono text-xs break-all">{value}</span>
      <Button
        type="button"
        variant="ghost"
        size="icon-xs"
        aria-label={copied ? `${label} copied` : `Copy ${label}`}
        className="mt-px shrink-0"
        onClick={() => {
          void navigator.clipboard?.writeText(value)
            .then(() => setCopied(true))
            .catch(() => undefined)
        }}
      >
        {copied ? <CheckIcon aria-hidden="true" /> : <CopyIcon aria-hidden="true" />}
      </Button>
      <span aria-live="polite" className="sr-only">
        {copied ? `${label} copied` : ""}
      </span>
    </span>
  )
}
