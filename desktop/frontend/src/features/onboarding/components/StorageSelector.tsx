import { useState } from "react"
import { ChevronDown, Cloud, Database, HardDrive } from "lucide-react"

import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "@/components/ui/collapsible"
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group"
import type { OnboardingStorageType } from "../contracts"
import { cn } from "@/lib/utils"
import { OnboardingTooltip } from "./OnboardingTooltip"

const OPTION_CLASS =
  "flex cursor-pointer items-start gap-3 rounded-surface border bg-card p-3 transition-colors outline-none hover:bg-hover has-focus-visible:ring-2 has-focus-visible:ring-ring/50 has-disabled:cursor-not-allowed has-disabled:opacity-60 motion-reduce:transition-none"
const ICON_CLASS =
  "flex size-9 shrink-0 items-center justify-center rounded-control bg-secondary text-secondary-foreground"

const REMOTE_OPTIONS: {
  value: Exclude<OnboardingStorageType, "local">
  label: string
  ariaLabel: string
  icon: typeof Cloud
  description: string
}[] = [
  {
    value: "mongodb",
    label: "User-managed MongoDB",
    ariaLabel: "Use zero-knowledge MongoDB storage",
    icon: Cloud,
    description:
      "Uses your own MongoDB deployment, which must support transactions. Records are encrypted before they leave this device, and the connection URI is never written to the profile configuration or browser storage.",
  },
  {
    value: "postgresql",
    label: "PostgreSQL server",
    ariaLabel: "Use zero-knowledge PostgreSQL storage",
    icon: Database,
    description:
      "Uses your own PostgreSQL server (self-hosted or managed) with a dedicated Trvaru schema. Records are encrypted before they leave this device, and the connection URL is never written to the profile configuration or browser storage.",
  },
  {
    value: "neon",
    label: "Neon serverless Postgres",
    ariaLabel: "Use zero-knowledge Neon storage",
    icon: Cloud,
    description:
      "Uses a Neon project endpoint; pooled and direct hosts both work and transport is always encrypted. Records are encrypted before they leave this device, and the connection string is never written to the profile configuration or browser storage.",
  },
]

export function StorageSelector({
  value,
  disabled = false,
  onChange,
}: {
  value: OnboardingStorageType
  disabled?: boolean
  onChange: (value: OnboardingStorageType) => void
}) {
  const [advancedOpen, setAdvancedOpen] = useState(false)
  const remoteOpen = advancedOpen || value !== "local"

  return (
    <div className="flex flex-col gap-3">
      <RadioGroup
        value={value}
        disabled={disabled}
        onValueChange={(nextValue) => {
          if (
            nextValue === "local" ||
            nextValue === "mongodb" ||
            nextValue === "postgresql" ||
            nextValue === "neon"
          ) {
            onChange(nextValue)
          }
        }}
        gap="3"
        aria-label="Storage type"
      >
        <label
          className={cn(
            OPTION_CLASS,
            value === "local" && "border-ring bg-selected",
          )}
        >
          <RadioGroupItem
            value="local"
            aria-label="Use a local encrypted container"
            className="mt-1"
          />
          <span className="flex min-w-0 flex-1 items-start gap-3">
            <span className={ICON_CLASS}>
              <HardDrive className="size-4" aria-hidden="true" />
            </span>
            <span className="min-w-0 flex-1">
              <span className="flex flex-wrap items-center gap-2 text-sm font-medium">
                Local encrypted container
              </span>
              <span className="mt-1 block text-caption text-muted-foreground">
                Keeps the encrypted database on this device. Best for a first
                installation and does not require a remote service.
              </span>
            </span>
          </span>
        </label>

        <Collapsible open={remoteOpen} onOpenChange={setAdvancedOpen}>
          <div className="flex items-center gap-1">
            <CollapsibleTrigger
              type="button"
              variant="framed"
              className="min-w-0 flex-1"
            >
              <span>Advanced storage: zero-knowledge remote database</span>
              <ChevronDown
                className={cn(
                  "size-4 transition-transform motion-reduce:transition-none",
                  remoteOpen && "rotate-180",
                )}
                aria-hidden="true"
              />
            </CollapsibleTrigger>
            <OnboardingTooltip
              label="About zero-knowledge remote storage"
              content="A remote datastore stores opaque encrypted records only. It cannot decrypt vault contents, but it can withhold or delete data. Trvaru checks transport encryption and transaction support before using it."
            />
          </div>
          <CollapsibleContent inset="md" animate>
            <div className="flex flex-col gap-3">
              {REMOTE_OPTIONS.map((option) => {
                const Icon = option.icon
                return (
                  <label
                    key={option.value}
                    className={cn(
                      OPTION_CLASS,
                      value === option.value && "border-ring bg-selected",
                    )}
                  >
                    <RadioGroupItem
                      value={option.value}
                      aria-label={option.ariaLabel}
                      className="mt-1"
                    />
                    <span className="flex min-w-0 flex-1 items-start gap-3">
                      <span className={ICON_CLASS}>
                        <Icon className="size-4" aria-hidden="true" />
                      </span>
                      <span className="min-w-0 flex-1">
                        <span className="flex flex-wrap items-center gap-2 text-sm font-medium">
                          {option.label}
                        </span>
                        <span className="mt-1 block text-caption text-muted-foreground">
                          {option.description}
                        </span>
                      </span>
                    </span>
                  </label>
                )
              })}
            </div>
          </CollapsibleContent>
        </Collapsible>
      </RadioGroup>
    </div>
  )
}
