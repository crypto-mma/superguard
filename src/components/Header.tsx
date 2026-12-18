import type { CopySet } from '../lib/i18n';
import { REPO_URL } from '../lib/markets';
import type { Lang } from '../lib/urlState';
import { ExternalLinkIcon, GlobeIcon, LockIcon } from './Icons';

interface HeaderProps {
  lang: Lang;
  copy: CopySet;
  onLangChange: (lang: Lang) => void;
}

export function Header({ lang, copy, onLangChange }: HeaderProps) {
  return (
    <header className="sticky top-0 z-30 w-full border-b border-[#E5E8EB] bg-white lg:static">
      <div className="mx-auto flex w-full max-w-[1040px] flex-wrap items-center justify-between gap-x-3 gap-y-2 px-4 py-3.5 sm:px-6 sm:py-4">
        <div className="flex items-center gap-2.5 sm:gap-3">
          <span className="text-[21px] font-bold tracking-[-0.02em] text-[#191F28] sm:text-[22px]">
            SuperGuard
          </span>
          <div className="hidden items-center gap-2 sm:flex">
            <span className="inline-flex items-center gap-1 rounded-full border border-[#E5E8EB] bg-[#F2F4F6] px-2.5 py-1 text-[12px] font-medium text-[#6B7684]">
              <LockIcon className="h-3.5 w-3.5" />
              <span>{copy.noWalletBadge}</span>
            </span>
            <a
              href={REPO_URL}
              target="_blank"
              rel="noopener noreferrer"
              className="inline-flex items-center gap-1 rounded-full border border-[#E5E8EB] bg-[#F2F4F6] px-2.5 py-1 text-[12px] font-medium text-[#6B7684] transition-colors hover:border-[#D0D5DD] hover:text-[#191F28]"
            >
              <span>{copy.openSourceBadge}</span>
              <ExternalLinkIcon className="h-3 w-3" />
            </a>
          </div>
        </div>

        <div
          aria-label="Language toggle"
          role="group"
          className="inline-flex items-center rounded-lg border border-[#E5E8EB] bg-[#F2F4F6] p-0.5"
        >
          <button
            type="button"
            id="lang-en"
            aria-pressed={lang === 'en'}
            onClick={() => onLangChange('en')}
            className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 text-[13px] font-semibold transition-all ${
              lang === 'en'
                ? 'bg-white text-[#191F28] shadow-xs'
                : 'text-[#6B7684] hover:text-[#191F28]'
            }`}
          >
            <GlobeIcon className="h-3.5 w-3.5" />
            <span>EN</span>
          </button>
          <button
            type="button"
            id="lang-ko"
            aria-pressed={lang === 'ko'}
            onClick={() => onLangChange('ko')}
            className={`inline-flex items-center rounded-md px-2.5 py-1 text-[13px] font-semibold transition-all ${
              lang === 'ko'
                ? 'bg-white text-[#191F28] shadow-xs'
                : 'text-[#6B7684] hover:text-[#191F28]'
            }`}
          >
            <span>KO</span>
          </button>
        </div>

        <div className="flex w-full items-center gap-2 sm:hidden">
          <span className="inline-flex items-center gap-1 rounded-full border border-[#E5E8EB] bg-[#F2F4F6] px-2.5 py-0.5 text-[11px] font-medium text-[#6B7684]">
            <LockIcon className="h-3 w-3" />
            <span>{copy.noWalletBadge}</span>
          </span>
          <a
            href={REPO_URL}
            target="_blank"
            rel="noopener noreferrer"
            className="inline-flex items-center gap-1 rounded-full border border-[#E5E8EB] bg-[#F2F4F6] px-2.5 py-0.5 text-[11px] font-medium text-[#6B7684]"
          >
            <span>{copy.openSourceBadge}</span>
            <ExternalLinkIcon className="h-2.5 w-2.5" />
          </a>
        </div>
      </div>
    </header>
  );
}
