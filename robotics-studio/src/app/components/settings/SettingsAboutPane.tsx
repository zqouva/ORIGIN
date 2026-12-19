import type { TranslationKeys } from '@/shared/i18n';

interface SettingsAboutPaneProps {
  t: TranslationKeys;
}

export function SettingsAboutPane({ t }: SettingsAboutPaneProps) {
  return (
    <div className="overflow-hidden rounded-[12px] border border-border-black bg-panel-bg">
      <section className="flex items-start gap-3 px-4 py-3.5">
        <img src="/origin-mark.svg" alt="" width={40} height={40} className="h-10 w-10 shrink-0" />
        <div className="min-w-0 flex-1">
          <h3 className="text-[14px] font-semibold text-text-primary">ORIGIN Robotics Studio</h3>
          <p className="mt-1 text-[11.5px] leading-5 text-text-secondary">{t.aboutDescription}</p>
          <p className="mt-2 text-[10px] leading-4 text-text-tertiary">Third-party licenses and attribution are included with the application.</p>
        </div>
      </section>
    </div>
  );
}

export default SettingsAboutPane;
