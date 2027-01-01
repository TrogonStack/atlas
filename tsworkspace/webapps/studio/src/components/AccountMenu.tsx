import { LogOut, UserRound } from 'lucide-react';
import { useEffect, useState, type ReactNode, type Ref } from 'react';
import { Button } from '@/components/ui/button';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { cn } from '@/lib/utils';

interface Profile {
  name: string | null;
  username: string | null;
  email: string | null;
  avatar_url: string | null;
}

function initials(label: string): string {
  const words = label.split(/\s+/).filter(Boolean);
  const picked = words.length > 1 ? [words[0], words[words.length - 1]] : words;
  return picked.map((word) => [...word][0].toUpperCase()).join('');
}

function Avatar({ label, url }: { label?: string; url?: string | null }) {
  const [broken, setBroken] = useState(false);
  if (url && !broken) {
    return <img src={url} alt="" className="size-full object-cover" onError={() => setBroken(true)} />;
  }
  return label ? <span aria-hidden="true">{initials(label)}</span> : <UserRound aria-hidden="true" />;
}

export function AccountMenu({
  onSignedOut,
  collapsed = false,
  ref,
  children,
}: {
  onSignedOut: () => void;
  collapsed?: boolean;
  ref?: Ref<HTMLButtonElement>;
  children?: ReactNode;
}) {
  const [profile, setProfile] = useState<Profile>();
  const [state, setState] = useState<'idle' | 'pending' | 'failed'>('idle');

  useEffect(() => {
    let controller = new AbortController();
    async function load() {
      controller.abort();
      controller = new AbortController();
      const { signal } = controller;
      try {
        const response = await fetch('/auth/session', { signal, redirect: 'error' });
        const next = response.ok ? await response.json() : undefined;
        if (!signal.aborted && (response.ok || response.status === 401)) setProfile(next);
      } catch {
        // The menu still works without a profile, and signing out matters more.
      }
    }
    // Another tab can sign in as someone else, and every tab shares that session.
    function reload() {
      if (document.visibilityState === 'visible') load();
    }
    load();
    window.addEventListener('focus', reload);
    document.addEventListener('visibilitychange', reload);
    return () => {
      controller.abort();
      window.removeEventListener('focus', reload);
      document.removeEventListener('visibilitychange', reload);
    };
  }, []);

  async function signOut() {
    setState('pending');
    try {
      const response = await fetch('/auth/logout', { method: 'POST', redirect: 'error' });
      if (response.status === 204) {
        onSignedOut();
        return;
      }
    } catch {
      // Keep the page open until Studio confirms that the session ended.
    }
    setState('failed');
  }

  const label = profile?.name ?? profile?.username ?? profile?.email ?? undefined;
  const detail = [profile?.email, profile?.username].find((value) => value && value !== label);

  return (
    <>
      {state === 'failed' && (
        <span role="alert" className="text-xs text-red-600">
          Could not sign out. Try again.
        </span>
      )}
      <DropdownMenu>
        <DropdownMenuTrigger
          ref={ref}
          render={
            <Button
              variant="ghost"
              size="icon"
              aria-label={label ? `Account: ${label}` : 'Account'}
              title={label ?? 'Account'}
              className="shrink-0 rounded-full hover:bg-muted hover:text-foreground data-[popup-open]:bg-muted lg:h-10 lg:w-full lg:justify-start lg:rounded-lg lg:px-1"
            />
          }
        >
          <span className="flex size-8 shrink-0 items-center justify-center overflow-hidden rounded-full border border-input bg-card text-xs font-semibold text-card-foreground">
            <Avatar key={profile?.avatar_url} label={label} url={profile?.avatar_url} />
          </span>
          <span
            className={cn(
              'hidden min-w-0 truncate lg:block motion-safe:lg:transition-[opacity,visibility]',
              collapsed
                ? 'lg:invisible lg:opacity-0 motion-safe:lg:duration-75'
                : 'motion-safe:lg:delay-100 motion-safe:lg:duration-150',
            )}
          >
            {label ?? 'Account'}
          </span>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start" className="min-w-[max(11rem,var(--anchor-width))]">
          {label && (
            <>
              <div className="max-w-64 px-2 py-1.5">
                <div className="truncate font-medium">{label}</div>
                {detail && <div className="truncate text-muted-foreground">{detail}</div>}
              </div>
              <DropdownMenuSeparator className="my-1" />
            </>
          )}
          {children}
          <DropdownMenuItem className="max-lg:min-h-11" disabled={state === 'pending'} onClick={signOut}>
            <LogOut aria-hidden="true" />
            Sign out
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </>
  );
}
