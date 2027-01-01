import { Dialog } from '@base-ui/react/dialog';
import { Tooltip } from '@base-ui/react/tooltip';
import {
  BookOpen,
  ChevronDown,
  Compass,
  FlaskConical,
  FolderTree,
  LayoutGrid,
  Menu,
  RefreshCw,
  ScrollText,
  X,
} from 'lucide-react';
import {
  createContext,
  lazy,
  Suspense,
  useContext,
  useEffect,
  useRef,
  useState,
  type MouseEvent,
  type ReactNode,
} from 'react';
import { AccountMenu } from '@/components/AccountMenu';
import { Button } from '@/components/ui/button';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { PageLoading } from '@/components/ui/loading-state';
import { readBranchFromUrl, withBranchQuery } from '@/lib/branch';
import { DECISIONS_PATH } from '@/lib/decision-log';
import { useStudioFeatureFlags } from '@/lib/feature-flags';
import { cn } from '@/lib/utils';

const FeaturePreviewDialog = lazy(() =>
  import('@/components/FeaturePreviewDialog').then((m) => ({ default: m.FeaturePreviewDialog })),
);

const sections = {
  overview: { label: 'Overview', href: '/', icon: LayoutGrid },
  glossary: { label: 'Glossary', href: '/glossary', icon: BookOpen },
  vocabularies: { label: 'Vocabulary explorer', href: '/vocabularies', icon: Compass },
  decisions: { label: 'Decision logs', href: DECISIONS_PATH, icon: ScrollText },
  namespaces: { label: 'Namespaces', href: '/namespaces', icon: FolderTree },
};

type Section = keyof typeof sections;

const pageColumn = 'mx-auto w-full max-w-7xl px-4 sm:px-6';

// Icons never shift: labels are gone before the sidebar edge reaches them, and
// return once it has passed.
function sidebarFade(collapsed = false) {
  return cn(
    'motion-safe:lg:transition-[opacity,visibility]',
    collapsed ? 'lg:opacity-0 motion-safe:lg:duration-75' : 'motion-safe:lg:delay-100 motion-safe:lg:duration-150',
  );
}

interface StudioShellProps {
  section: Section;
  detail: boolean;
  onNavigate: (href: string) => void;
  onSignedOut?: () => void;
  children: ReactNode;
}

const Navigate = createContext<StudioShellProps['onNavigate'] | undefined>(undefined);

export function StudioShell({ children, onNavigate, ...navigation }: StudioShellProps) {
  return (
    <Navigate value={onNavigate}>
      <div
        className={cn(
          'grid min-h-dvh grid-cols-1 grid-rows-[auto_1fr] bg-card text-foreground lg:grid-cols-[auto_minmax(0,1fr)] lg:grid-rows-[1fr]',
          navigation.section === 'vocabularies' && 'vocabulary-workspace',
        )}
      >
        <StudioNavigation {...navigation} />
        <div className="flex min-w-0 flex-col">{children}</div>
      </div>
    </Navigate>
  );
}

export function StudioSectionLoading({ section }: { section: Section }) {
  return (
    <main className="flex flex-1 flex-col">
      <PageLoading>Opening {sections[section].label}…</PageLoading>
    </main>
  );
}

// Only links between Studio sections opt in. External references and model boards keep normal browser navigation.
interface StudioLinkProps {
  href: string;
  children: ReactNode;
  className?: string;
  title?: string;
  tooltip?: string;
  tooltipDisabled?: boolean;
  onNavigate?: () => void;
  'aria-current'?: 'page' | 'location';
}

export function StudioLink({ href, children, onNavigate, tooltip, tooltipDisabled, ...props }: StudioLinkProps) {
  const navigate = useContext(Navigate);
  function followLink(event: MouseEvent<HTMLAnchorElement>) {
    if (
      !navigate ||
      event.defaultPrevented ||
      event.button !== 0 ||
      event.metaKey ||
      event.ctrlKey ||
      event.shiftKey ||
      event.altKey ||
      event.currentTarget.origin !== window.location.origin
    ) {
      return;
    }
    event.preventDefault();
    onNavigate?.();
    navigate(event.currentTarget.href);
  }
  const link = (
    <a href={href} {...props} onClick={followLink}>
      {children}
    </a>
  );
  if (!tooltip) return link;
  return (
    <Tooltip.Root disabled={tooltipDisabled}>
      <Tooltip.Trigger render={link} delay={200} />
      <Tooltip.Portal>
        <Tooltip.Positioner side="right" sideOffset={8} className="z-20">
          <Tooltip.Popup
            role="tooltip"
            className="rounded-md bg-foreground px-2.5 py-1.5 text-xs font-medium text-card shadow-sm"
          >
            {tooltip}
          </Tooltip.Popup>
        </Tooltip.Positioner>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}

type DestinationsProps = Pick<StudioShellProps, 'section' | 'detail'> & {
  showExplorer: boolean;
  collapsed?: boolean;
  onNavigate?: () => void;
};

function Destinations({ section, detail, showExplorer, collapsed, onNavigate }: DestinationsProps) {
  const branch = readBranchFromUrl();
  return (
    <nav aria-label="Studio navigation" className="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto p-3 pt-1">
      {Object.entries(sections).map(([key, { label, href, icon: Icon }]) => {
        if (key === 'vocabularies' && !showExplorer) return null;
        const active = section === key;
        return (
          <StudioLink
            key={key}
            href={withBranchQuery(href, branch)}
            onNavigate={onNavigate}
            tooltip={label}
            tooltipDisabled={!collapsed}
            aria-current={active ? (detail ? 'location' : 'page') : undefined}
            className={cn(
              'flex min-h-11 shrink-0 items-center gap-3 overflow-hidden rounded-lg px-3 text-sm whitespace-nowrap font-medium tracking-[-0.01em] transition-colors focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring lg:min-h-10 lg:px-[11px]',
              active
                ? 'bg-card text-foreground shadow-xs ring-1 ring-border [&_svg]:text-primary'
                : 'text-muted-foreground hover:bg-muted hover:text-foreground',
            )}
          >
            <Icon className="size-4.5 shrink-0" strokeWidth={1.8} aria-hidden="true" />
            <span className={sidebarFade(collapsed)}>{label}</span>
          </StudioLink>
        );
      })}
    </nav>
  );
}

// The filled pane stands for the sidebar, so it narrows and widens with it.
function SidebarIcon({ collapsed }: { collapsed: boolean }) {
  return (
    <svg viewBox="0 0 20 20" fill="none" aria-hidden="true">
      <rect x="2.25" y="3.25" width="15.5" height="13.5" rx="3.5" stroke="currentColor" strokeWidth="1.5" />
      <rect
        x="4.75"
        y="5.75"
        width="5"
        height="8.5"
        rx="1.25"
        className={cn(
          'origin-[4.75px_10px] fill-primary motion-safe:transition-transform motion-safe:duration-250 motion-safe:ease-in-out',
          collapsed && 'scale-x-40',
        )}
      />
    </svg>
  );
}

function StudioBrand({ collapsed = false }: { collapsed?: boolean }) {
  return (
    <span className="flex items-center gap-2.5 whitespace-nowrap text-base font-semibold tracking-tight">
      <span className="studio-mark text-2xl lg:text-[1.625rem]" aria-hidden>
        <span />
      </span>
      <span className={collapsed ? 'lg:sr-only' : undefined}>Atlas Studio</span>
    </span>
  );
}

function MobileNavigation(props: DestinationsProps) {
  const [open, setOpen] = useState(false);
  const close = () => setOpen(false);
  useEffect(() => {
    if (!open) return;
    const desktop = window.matchMedia('(min-width: 64rem)');
    desktop.addEventListener('change', close);
    window.addEventListener('popstate', close);
    return () => {
      desktop.removeEventListener('change', close);
      window.removeEventListener('popstate', close);
    };
  }, [open]);

  return (
    <Dialog.Root open={open} onOpenChange={setOpen}>
      <Dialog.Trigger
        aria-label="Open navigation"
        render={<Button variant="ghost" size="icon" className="size-11 lg:hidden [&_svg]:size-5" />}
      >
        <Menu aria-hidden />
      </Dialog.Trigger>
      <Dialog.Portal className={props.section === 'vocabularies' ? 'vocabulary-workspace' : undefined}>
        <Dialog.Backdrop className="fixed inset-0 z-30 bg-black/25 backdrop-blur-[2px] motion-safe:transition-opacity motion-safe:duration-300 motion-safe:data-[ending-style]:duration-200 data-[ending-style]:opacity-0 data-[starting-style]:opacity-0" />
        <Dialog.Popup className="fixed inset-y-0 left-0 z-40 flex w-[min(18rem,calc(100vw-3rem))] flex-col bg-background text-foreground shadow-xl outline-none motion-safe:transition-transform motion-safe:duration-300 motion-safe:ease-(--ease-drawer) data-[ending-style]:-translate-x-full motion-safe:data-[ending-style]:duration-200 data-[starting-style]:-translate-x-full">
          <Dialog.Title className="sr-only">Studio navigation</Dialog.Title>
          <div className="flex h-17 shrink-0 items-center gap-2 pr-2 pl-5">
            <StudioBrand />
            <Dialog.Close
              aria-label="Close navigation"
              render={<Button variant="ghost" size="icon" className="ml-auto size-11 [&_svg]:size-5" />}
            >
              <X aria-hidden />
            </Dialog.Close>
          </div>
          <Destinations {...props} onNavigate={close} />
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

function StudioNavigation({
  section,
  detail,
  onSignedOut,
}: Pick<StudioShellProps, 'section' | 'detail' | 'onSignedOut'>) {
  const [featureFlags, setFeatureFlag] = useStudioFeatureFlags();
  const [previewOpen, setPreviewOpen] = useState(false);
  const previewTrigger = useRef<HTMLButtonElement>(null);
  const [collapsed, setCollapsed] = useState(false);
  const destinations = { section, detail, showExplorer: featureFlags.vocabularyExplorer };
  const toggleLabel = collapsed ? 'Expand sidebar' : 'Collapse sidebar';
  const previewItem = (
    <DropdownMenuItem className="max-lg:min-h-11" onClick={() => setPreviewOpen(true)}>
      <FlaskConical aria-hidden />
      Feature Preview
    </DropdownMenuItem>
  );

  return (
    <header
      className={cn(
        'sticky top-0 z-10 flex shrink-0 items-center justify-between border-b border-border bg-background pr-3 pl-1.5 lg:h-dvh lg:flex-col lg:items-stretch lg:overflow-x-clip lg:border-r lg:border-b-0 lg:px-0',
        'motion-safe:lg:transition-[width] motion-safe:lg:duration-250 motion-safe:lg:ease-in-out',
        collapsed ? 'lg:w-16' : 'lg:w-60',
      )}
    >
      <div className="flex h-14 shrink-0 items-center gap-1 lg:h-17 lg:pl-5">
        <MobileNavigation {...destinations} />
        {onSignedOut ? (
          <div className={cn(sidebarFade(collapsed), collapsed && 'lg:invisible')}>
            <StudioBrand />
          </div>
        ) : (
          <DropdownMenu>
            <DropdownMenuTrigger
              ref={previewTrigger}
              aria-label="Studio menu"
              title="Studio menu"
              render={
                <Button
                  variant="ghost"
                  className={cn(
                    '-mx-1.5 h-11 gap-1.5 px-1.5 hover:bg-muted data-[popup-open]:bg-muted',
                    collapsed &&
                      'lg:absolute lg:bottom-3 lg:left-3 lg:mx-0 lg:size-10 motion-safe:lg:animate-[fade-in_300ms_ease-out]',
                  )}
                />
              }
            >
              <StudioBrand collapsed={collapsed} />
              <ChevronDown aria-hidden className={cn('text-muted-foreground', collapsed && 'lg:hidden')} />
            </DropdownMenuTrigger>
            <DropdownMenuContent align="start" finalFocus={previewOpen ? false : previewTrigger}>
              {previewItem}
            </DropdownMenuContent>
          </DropdownMenu>
        )}
        <Button
          variant="ghost"
          size="icon"
          className="hidden text-muted-foreground lg:absolute lg:top-4.5 lg:right-3.75 lg:inline-flex [&_svg]:size-5"
          aria-label={toggleLabel}
          aria-expanded={!collapsed}
          title={toggleLabel}
          onClick={() => setCollapsed(!collapsed)}
        >
          <SidebarIcon collapsed={collapsed} />
        </Button>
      </div>
      <div className={cn('hidden min-h-0 flex-1 lg:flex', collapsed && !onSignedOut && 'lg:mb-16')}>
        <Destinations {...destinations} collapsed={collapsed} />
      </div>
      {onSignedOut && (
        <div className="flex flex-wrap items-center gap-2 lg:p-3">
          <AccountMenu ref={previewTrigger} onSignedOut={onSignedOut} collapsed={collapsed}>
            {previewItem}
          </AccountMenu>
        </div>
      )}
      {previewOpen && (
        <Suspense fallback={null}>
          <FeaturePreviewDialog
            open={previewOpen}
            onOpenChange={setPreviewOpen}
            featureFlags={featureFlags}
            onFeatureFlagChange={setFeatureFlag}
            finalFocus={previewTrigger}
          />
        </Suspense>
      )}
    </header>
  );
}

interface StudioPageProps {
  section: Section;
  title?: ReactNode;
  breadcrumb?: ReactNode;
  description?: ReactNode;
  actions?: ReactNode;
  search?: ReactNode;
  onRefresh?: () => void;
  filters?: ReactNode;
  canvas?: boolean;
  footer?: ReactNode;
  children: ReactNode;
}

export function StudioPage({
  section,
  title,
  breadcrumb,
  description,
  actions,
  search,
  onRefresh,
  filters,
  canvas = false,
  footer,
  children,
}: StudioPageProps) {
  return (
    <div className={cn('flex flex-col bg-card text-foreground', canvas ? 'min-h-0 flex-1' : 'grow shrink-0')}>
      <div className="shrink-0 border-b border-border bg-card">
        <div className={cn(pageColumn, '@container flex flex-col gap-3 py-3 sm:py-4')}>
          {breadcrumb}
          <div
            className={cn(
              'grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-3 gap-y-1 sm:min-h-9 @2xl:flex',
              section === 'overview' &&
                '@4xl:grid @4xl:grid-cols-[minmax(19.5rem,1fr)_minmax(0,26rem)_minmax(19.5rem,1fr)]',
            )}
          >
            <div className="contents wrap-anywhere @2xl:flex @2xl:min-w-0 @2xl:flex-1 @2xl:flex-col @2xl:gap-1">
              <h1 className="flex flex-wrap items-center gap-2 text-lg font-semibold tracking-tight">
                {title ?? sections[section].label}
              </h1>
              {description && (
                <div className="col-span-full row-start-2 text-sm text-muted-foreground">{description}</div>
              )}
            </div>
            {actions && (
              <div
                className={cn(
                  'col-span-full row-start-3 flex min-w-0 flex-wrap items-center gap-2.5 pt-2 @2xl:pt-0',
                  section === 'overview'
                    ? 'sm:flex-nowrap @2xl:max-w-[calc(100%-7rem)] @4xl:contents'
                    : '@2xl:max-w-2/3',
                )}
              >
                {search && <div className="order-last w-full sm:w-64 @2xl:order-none @4xl:w-full">{search}</div>}
                {section === 'overview' ? (
                  <div className="w-full sm:w-auto @4xl:col-start-3 @4xl:justify-self-end">{actions}</div>
                ) : (
                  actions
                )}
              </div>
            )}
            {onRefresh && (
              <Button
                variant="outline"
                className="col-start-2 row-start-1 h-10 px-3 text-[13px] sm:h-9"
                onClick={onRefresh}
              >
                <RefreshCw aria-hidden="true" />
                Refresh
              </Button>
            )}
          </div>
          {filters}
        </div>
      </div>
      <main
        className={cn(
          'flex min-w-0 flex-1 flex-col',
          canvas ? 'min-h-68 sm:min-h-80' : [pageColumn, 'gap-4 py-3 sm:gap-6 sm:py-6'],
        )}
      >
        {children}
      </main>
      {footer && (
        <footer className={pageColumn}>
          <div className="border-t border-border py-4 text-xs wrap-anywhere text-muted-foreground">{footer}</div>
        </footer>
      )}
    </div>
  );
}
