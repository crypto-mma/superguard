import type { CopySet } from '../lib/i18n';
import type { AspectRatio } from '../lib/urlState';
import { DownloadIcon, LinkIcon } from './Icons';

interface ActionBarProps {
  ratio: AspectRatio;
  isExporting: boolean;
  copy: CopySet;
  onRatioChange: (ratio: AspectRatio) => void;
  onDownloadPng: () => void;
  onCopyLink: () => void;
}

export function ActionBar({
  ratio,
  isExporting,
  copy,
  onRatioChange,
  onDownloadPng,
  onCopyLink,
}: ActionBarProps) {
  return (
    <section aria-label="Export and share actions" className="space-y-3 pt-1">
      <div className="flex flex-col items-stretch gap-2.5 sm:flex-row sm:items-center">
        {/* 16:9 / 4:5 Ratio Toggle */}
        <div
          aria-label="Export aspect ratio"
          role="group"
          className="inline-flex shrink-0 items-center justify-center rounded-xl border border-[#E5E8EB] bg-white p-1"
        >
          {(['16:9', '4:5'] as const).map((opt) => {
            const active = ratio === opt;
            return (
              <button
                key={opt}
                type="button"
                id={`ratio-${opt.replace(':', '-')}`}
                aria-pressed={active}
                onClick={() => onRatioChange(opt)}
                className={`flex-1 rounded-lg px-3 py-2 text-[13px] font-semibold tabular-nums transition-all sm:flex-initial ${
                  active
                    ? 'bg-[#F2F4F6] text-[#191F28]'
                    : 'text-[#6B7684] hover:text-[#191F28]'
                }`}
              >
                {opt}
              </button>
            );
          })}
        </div>

        {/* Full-width Primary Download Button */}
        <button
          type="button"
          id="download-png-btn"
          disabled={isExporting}
          onClick={onDownloadPng}
          className="inline-flex h-12 w-full items-center justify-center gap-2 rounded-xl bg-[#3A4BE0] px-5 text-[15px] font-semibold text-white transition-all duration-150 hover:bg-[#2F3FC9] active:scale-[0.99] disabled:opacity-70 sm:w-auto sm:flex-1"
        >
          <DownloadIcon className="h-[18px] w-[18px]" />
          <span>{isExporting ? copy.exportingCardBtn : copy.downloadCardBtn}</span>
        </button>

        {/* Secondary Copy Link Button */}
        <button
          type="button"
          id="copy-link-btn"
          onClick={onCopyLink}
          className="inline-flex h-12 shrink-0 items-center justify-center gap-2 rounded-xl border border-[#E5E8EB] bg-white px-4 text-[15px] font-semibold text-[#191F28] transition-all duration-150 hover:bg-[#F8F9FB] active:scale-[0.99]"
        >
          <LinkIcon className="h-[18px] w-[18px]" />
          <span>{copy.copyLinkBtn}</span>
        </button>
      </div>

      {/* Single Muted Disclaimer Line (no duplicate footer) */}
      <p className="break-keep pt-1 text-center text-[12px] font-medium text-[#6B7684] sm:text-left">
        {copy.disclaimerLine}
      </p>
    </section>
  );
}
