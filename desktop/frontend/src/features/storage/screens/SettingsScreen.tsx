import { useCallback, useEffect, useRef, useState } from "react"
import { RefreshCw, ShieldAlert } from "lucide-react"

import { Page, PageBody, PageHeader, PageInset } from "@/components/layout/page"
import { Section } from "@/components/layout/section"
import { Button } from "@/components/ui/button"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { AppearanceScreen } from "@/features/appearance/screens/AppearanceScreen"
import type { SettingsSectionId } from "@/features/settings-navigation"
import { AboutTrvaruScreen, UpdatesSettingsSection, UpdatesSummaryPanel } from "@/features/updates/updates"
import type { ProfileSummary, StorageService, VaultMetadata } from "../contracts"
import {
  NameVaultDialog,
  ProfilesSection,
  RemoveProfileDialog,
  RemoveVaultDialog,
  StorageDatabaseSection,
  SwitchProfileDialog,
  SwitchVaultDialog,
  VaultsSection,
} from "./SettingsSections"
import { MoveStorageDialog } from "./MoveStorageDialog"
import { WorkspaceSection } from "./WorkspaceSection"
import { useSettingsData } from "./settings-data"

type Props = {
  service: StorageService
  onProfileChanged: () => void
  onVaultChanged: (vaultId?: string) => void
  settingsSectionRequest?: {
    section: SettingsSectionId
    nonce: number
  } | null
}

import { SETTINGS_SECTIONS, nearestSectionId, type SettingsSection } from "./settings-sections"


/**
 * Settings shell: one page-title header, one scroll container, and six
 * stacked sections. The right rail (desktop widths) mirrors the section
 * list and highlights the section under the reading line; narrow widths
 * get a compact jump select in the header instead. All sections mount
 * together, so navigation is scroll only — no tab state, no unmounting.
 *
 * Deep links (titlebar menu) arrive as `settingsSectionRequest` and scroll
 * the target section into view once the page is mounted.
 */
export function SettingsScreen({ service, onProfileChanged, onVaultChanged, settingsSectionRequest }: Props) {
  const data = useSettingsData(service)
  const scrollRef = useRef<HTMLDivElement | null>(null)
  const sectionRefs = useRef(new Map<string, HTMLElement>())
  const [activeSection, setActiveSection] = useState<SettingsSection["id"]>(SETTINGS_SECTIONS[0].id)
  const requestNonce = useRef(0)
  const [createVaultOpen, setCreateVaultOpen] = useState(false)
  const [renameTarget, setRenameTarget] = useState<VaultMetadata | null>(null)
  const [switchProfileTarget, setSwitchProfileTarget] = useState<ProfileSummary | null>(null)
  const [renameProfileTarget, setRenameProfileTarget] = useState<ProfileSummary | null>(null)
  const [moveStorageTarget, setMoveStorageTarget] = useState<ProfileSummary | null>(null)
  const [removeProfileTarget, setRemoveProfileTarget] = useState<ProfileSummary | null>(null)
  const [switchVaultTarget, setSwitchVaultTarget] = useState<VaultMetadata | null>(null)
  const [removeVaultTarget, setRemoveVaultTarget] = useState<VaultMetadata | null>(null)

  const registerSection = useCallback((id: string) => (node: HTMLElement | null) => {
    if (node) sectionRefs.current.set(id, node)
    else sectionRefs.current.delete(id)
  }, [])

  const scrollToSection = useCallback((id: SettingsSectionId) => {
    const scroller = scrollRef.current
    const target = sectionRefs.current.get(id)
    if (!scroller || !target) return
    const top = target.getBoundingClientRect().top - scroller.getBoundingClientRect().top + scroller.scrollTop
    scroller.scrollTo({ top: Math.max(0, top - 16), behavior: "smooth" })
    setActiveSection(id)
  }, [])

  // Deep-link requests (titlebar menu, version surfaces) activate the
  // target section during render so the rail/highlight update in the same
  // commit as the request.
  const [prevSectionRequest, setPrevSectionRequest] = useState<
    Props["settingsSectionRequest"]
  >(undefined)
  if (prevSectionRequest !== settingsSectionRequest) {
    setPrevSectionRequest(settingsSectionRequest)
    if (settingsSectionRequest) {
      setActiveSection(settingsSectionRequest.section)
    }
  }

  // The scroll itself retries in an effect: the page mounts before data
  // resolves, and section heights settle as loading states replace content,
  // so retry briefly until the target is measurable instead of landing short.
  useEffect(() => {
    if (!settingsSectionRequest) return
    let frames = 0
    let cancelled = false
    const untilReady = () => {
      if (cancelled) return
      scrollToSection(settingsSectionRequest.section)
      frames += 1
      if (frames < 12) requestAnimationFrame(untilReady)
    }
    const start = requestAnimationFrame(untilReady)
    return () => {
      cancelled = true
      cancelAnimationFrame(start)
    }
  }, [settingsSectionRequest, scrollToSection])

  // Track which section sits under the reading line (top eighth of the
  // scroll region) so the rail and the jump select stay in sync. A rAF
  // throttle keeps this cheap on long scrolls.
  useEffect(() => {
    const scroller = scrollRef.current
    if (!scroller) return
    let frame = 0
    const measure = () => {
      frame = 0
      const scrollerTop = scroller.getBoundingClientRect().top
      const line = scrollerTop + scroller.clientHeight / 8
      const tops = SETTINGS_SECTIONS.flatMap((section) => {
        const node = sectionRefs.current.get(section.id)
        return node ? [{ id: section.id, top: node.getBoundingClientRect().top }] : []
      })
      const next = nearestSectionId(tops, line)
      if (next) {
        setActiveSection((current) =>
          SETTINGS_SECTIONS.some((section) => section.id === next)
            ? (next as SettingsSection["id"])
            : current,
        )
      }
    }
    const onScroll = () => {
      if (!frame) frame = requestAnimationFrame(measure)
    }
    measure()
    scroller.addEventListener("scroll", onScroll, { passive: true })
    return () => {
      scroller.removeEventListener("scroll", onScroll)
      if (frame) cancelAnimationFrame(frame)
    }
  }, [])

  const jumpToSection = (id: SettingsSectionId) => {
    requestNonce.current += 1
    scrollToSection(id)
  }

  return (
    <Page className="@container" scroll={false}>
      <PageHeader
        title="Settings"
        description="Storage, profiles, vaults, and appearance for this installation."
        actions={
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={data.busy}
            onClick={() => void data.refresh()}
          >
            <RefreshCw aria-hidden="true" /> Refresh
          </Button>
        }
      >
        {/* Narrow widths: the rail would crowd the content, so a compact
            jump select (highlighting the section under the reading line)
            replaces it. It scrolls; it never filters or switches tabs. */}
        <Select
          value={activeSection}
          onValueChange={(value) => jumpToSection(value as SettingsSectionId)}
          items={SETTINGS_SECTIONS.map((section) => ({ value: section.id, label: section.label }))}
        >
          <SelectTrigger aria-label="Jump to settings section" className="w-full min-w-0 @min-[62rem]:hidden">
            <SelectValue>
              {(value: SettingsSectionId | undefined) => {
                const section = SETTINGS_SECTIONS.find((entry) => entry.id === value)
                if (!section) return "Settings section"
                const Icon = section.icon
                return (
                  <>
                    <Icon aria-hidden="true" className="size-4 shrink-0" />
                    <span className="truncate">{section.label}</span>
                  </>
                )
              }}
            </SelectValue>
          </SelectTrigger>
          {/* Standard dropdown placement: aligning the selected row over
              the trigger pushes the seven-row menu above the viewport when
              About is active. */}
          <SelectContent alignItemWithTrigger={false} scrollableList>
            {SETTINGS_SECTIONS.map((section) => {
              const Icon = section.icon
              return (
                <SelectItem key={section.id} value={section.id}>
                  <Icon aria-hidden="true" className="size-4 shrink-0" />
                  <span className="truncate">{section.label}</span>
                </SelectItem>
              )
            })}
          </SelectContent>
        </Select>
      </PageHeader>

      <PageBody flush className="flex-row items-stretch overflow-hidden @min-[62rem]:gap-8">
        <div ref={scrollRef} className="min-h-0 min-w-0 flex-1 overflow-x-clip overflow-y-auto">
          <PageBody>
            {data.error ? (
              <div
                className="flex flex-wrap items-center gap-2 rounded-surface border border-destructive/40 bg-destructive/5 p-3 text-sm"
                role="alert"
              >
                <ShieldAlert className="size-4 shrink-0 text-destructive" aria-hidden="true" />
                <span className="font-medium">Storage operation failed</span>
                <span className="text-muted-foreground">{data.error}</span>
              </div>
            ) : null}

            {/* One compact Updates panel, always on top: installed version,
                channel, and one clear status with the check/retry action
                beside it. Detail (preferences, manual-install guidance)
                stays in the Updates section below. Not a scroll-spy target:
                it is persistent context, not a navigable section. */}
            <UpdatesSummaryPanel />

            <div ref={registerSection("database")} className="scroll-mt-4">
              <StorageDatabaseSection data={data} />
            </div>
            <div ref={registerSection("workspace")} className="scroll-mt-4">
              <WorkspaceSection
                service={service}
                divided
                onWorkspaceChanged={onProfileChanged}
              />
            </div>
            <div ref={registerSection("profiles")} className="scroll-mt-4">
              <ProfilesSection
                data={data}
                divided
                onUseProfile={setSwitchProfileTarget}
                onRenameProfile={setRenameProfileTarget}
                onMoveStorage={setMoveStorageTarget}
                onRemoveProfile={setRemoveProfileTarget}
              />
            </div>
            <div ref={registerSection("settings-vaults")} className="scroll-mt-4">
              <VaultsSection
                data={data}
                divided
                onCreateVault={() => setCreateVaultOpen(true)}
                onRenameVault={setRenameTarget}
                onUseVault={setSwitchVaultTarget}
                onRemoveVault={setRemoveVaultTarget}
              />
            </div>
            <Section
              title="Appearance"
              id="settings-appearance"
              divided
              description="Theme, type, density, and motion for the whole interface. Applies immediately and stays local to this installation."
            >
              <div ref={registerSection("settings-appearance")}>
                <AppearanceScreen />
              </div>
            </Section>
            <Section
              title="Updates"
              id="settings-updates"
              divided
              description="Signed updates, checked in the background. Installation always waits for your confirmation."
            >
              <div ref={registerSection("settings-updates")}>
                <UpdatesSettingsSection />
              </div>
            </Section>
            <Section
              title="About"
              id="settings-about"
              divided
              description="Product information, resources, and legal notices."
            >
              <div ref={registerSection("settings-about")}>
                <AboutTrvaruScreen />
              </div>
            </Section>
          </PageBody>
        </div>

        <PageInset className="sticky top-0 hidden w-48 shrink-0 py-3 @min-[62rem]:block">
        {/* Settings rail: quiet tinted row plus the shared slim indicator,
            not a pill. Vault/profile switching lives above in VaultSelector
            and WorkspaceSection — this rail is page nav only. */}
        <nav
          aria-label="Settings sections"
          className="flex flex-col gap-(--spacing-group-tight) self-start"
        >
          {SETTINGS_SECTIONS.map((section) => {
            const Icon = section.icon
            const active = section.id === activeSection
            return (
              <button
                key={section.id}
                type="button"
                aria-current={active ? "page" : undefined}
                onClick={() => jumpToSection(section.id)}
                className={
                  active
                    ? "relative flex items-center gap-2 overflow-hidden rounded-control bg-selected px-3 py-2 text-left text-control font-medium text-selected-foreground outline-hidden transition-colors duration-(--motion-instant) focus-visible:ring-2 focus-visible:ring-ring/50"
                    : "relative flex items-center gap-2 overflow-hidden rounded-control px-3 py-2 text-left text-control text-muted-foreground transition-colors duration-(--motion-instant) outline-hidden hover:bg-hover hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring/50 active:bg-pressed"
                }
              >
                {active ? (
                  <span
                    aria-hidden="true"
                    className="absolute top-1/2 left-1 h-4 w-0.5 -translate-y-1/2 rounded-full bg-primary"
                  />
                ) : null}
                <Icon aria-hidden="true" className="size-4 shrink-0" />
                <span className="truncate">{section.label}</span>
              </button>
            )
          })}
        </nav>
        </PageInset>
      </PageBody>

      <NameVaultDialog
        open={createVaultOpen}
        maxLength={128}
        busy={data.busy}
        submitLabel="Create vault"
        title="Create vault"
        description="The new vault becomes active and the default for this profile. Its contents start empty."
        initialName=""
        onOpenChange={setCreateVaultOpen}
        onSubmit={async (name) => {
          const saved = await data.run(async () => {
            await service.createVault(name)
          })
          if (saved) onVaultChanged(undefined)
          return saved
        }}
      />
      <NameVaultDialog
        open={renameTarget !== null}
        maxLength={128}
        busy={data.busy}
        submitLabel="Rename vault"
        title={renameTarget ? `Rename vault ${renameTarget.name}` : "Rename vault"}
        description="Only the label changes; the vault identity, keys, and contents are unchanged."
        initialName={renameTarget?.name ?? ""}
        onOpenChange={(open) => !open && setRenameTarget(null)}
        onSubmit={async (name) => {
          if (!renameTarget) return false
          return data.run(async () => {
            await service.renameVault(renameTarget.id, name)
          })
        }}
      />
      <SwitchProfileDialog
        profile={switchProfileTarget}
        busy={data.busy}
        onOpenChange={(open) => !open && setSwitchProfileTarget(null)}
        onConfirm={async (profile) => {
          const switched = await data.run(async () => {
            await service.useProfile(profile.id)
          })
          if (switched) onProfileChanged()
          return switched
        }}
      />
      <NameVaultDialog
        open={renameProfileTarget !== null}
        maxLength={64}
        busy={data.busy}
        submitLabel="Rename profile"
        title={renameProfileTarget ? `Rename profile ${renameProfileTarget.id}` : "Rename profile"}
        description="Only the profile id changes; the database identity, owner key binding, revision anchors, and stored data are unchanged."
        fieldLabel="Profile id"
        initialName={renameProfileTarget?.id ?? ""}
        onOpenChange={(open) => !open && setRenameProfileTarget(null)}
        onSubmit={async (newId) => {
          if (!renameProfileTarget) return false
          const renamed = await data.run(async () => {
            await service.renameProfile(renameProfileTarget.id, newId)
          })
          if (renamed) onProfileChanged()
          return renamed
        }}
      />
      <MoveStorageDialog
        profile={moveStorageTarget}
        service={service}
        onOpenChange={(open) => !open && setMoveStorageTarget(null)}
        onMigrated={onProfileChanged}
      />
      <RemoveProfileDialog
        profile={removeProfileTarget}
        busy={data.busy}
        onOpenChange={(open) => !open && setRemoveProfileTarget(null)}
        onConfirm={async (profile) => {
          const removed = await data.run(async () => {
            await service.removeProfile(profile.id)
          })
          if (removed) onProfileChanged()
          return removed
        }}
      />
      <SwitchVaultDialog
        vault={switchVaultTarget}
        busy={data.busy}
        onOpenChange={(open) => !open && setSwitchVaultTarget(null)}
        onConfirm={async (vault) => {
          const switched = await data.run(async () => {
            await service.useVault(vault.id)
          })
          if (switched) onVaultChanged(vault.id)
          return switched
        }}
      />
      <RemoveVaultDialog
        vault={removeVaultTarget}
        busy={data.busy}
        onOpenChange={(open) => !open && setRemoveVaultTarget(null)}
        onConfirm={async (vault) => {
          return data.run(async () => {
            await service.removeVault(vault.id, vault.name, vault.vaultRevision)
          })
        }}
      />
    </Page>
  )
}
