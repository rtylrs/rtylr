import { canEffectiveAccess } from '@voxire/permissions';
import { canAnyEffectiveAccess } from '@voxire/permissions';
import { useUserStore } from '../../shared/stores/userStore';
import { GuideBeside } from '../../shared/components/GuideBeside';
import React, { useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { HelmetContainer } from '@voxire/components';
import { Plus, Tag, Trash2 } from 'lucide-react';
import { ConfirmDialog } from '../../shared/components/dash/ConfirmDialog';
import { Badge, Button, Input, Select } from '../../shared/components/ui';
import {
  useCreateMenuBanner,
  useDeleteMenuBanner,
  useMenuBanners,
} from '../../shared/hooks/queries/useMenu';
import { useStampCards, useUpsertStampCard } from '../../shared/hooks/queries/useMenuBuilder';
import { useTapRest } from '../../shared/hooks/useTapRest';
import { useMenuBranchProfile } from './useMenuBranchProfile';

const MenuPromosPage: React.FC = () => {
  const access = useUserStore((state) => state.user?.effectiveAccess);
  const canManageBanners = canAnyEffectiveAccess(access, ['menu:media:edit', 'menu:branding:edit']);
  const { t } = useTranslation();
  const { branches, selectedLocationId, setSelectedLocationId } = useMenuBranchProfile();

  const { data: banners = [] } = useMenuBanners();
  const createBanner = useCreateMenuBanner();
  const deleteBanner = useDeleteMenuBanner();

  const { data: stampCards = [] } = useStampCards(selectedLocationId);
  const upsertStampCard = useUpsertStampCard();

  const [bannerToDelete, setBannerToDelete] = useState<{ id: string; name: string } | null>(null);
  const [askingToDelete, setAskingToDelete] = useState(false);
  const deleteButtonRef = useRef<HTMLButtonElement | null>(null);
  const bannersHeadingRef = useRef<HTMLHeadingElement>(null);
  const deleteTapRest = useTapRest();

  const deleteChosenBanner = async (): Promise<void> => {
    if (!bannerToDelete) return;
    try {
      await deleteBanner.mutateAsync(bannerToDelete.id);
      // Its button goes with the banner, once the list is read again.
      deleteButtonRef.current = null;
    } catch {
      // The mutation shows the error, and the banner stays.
    }
  };

  const [bannerTitle, setBannerTitle] = useState('');
  const [bannerBody, setBannerBody] = useState('');
  const [stampTitle, setStampTitle] = useState('');
  const [stampTarget, setStampTarget] = useState('10');
  const [stampReward, setStampReward] = useState('');

  return (
    <>
      <HelmetContainer title={`${t('common.nav.menuPromos')} · rtylr`} />
      <div className="w-full max-w-5xl space-y-6">
        <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <div>
            <div className="flex items-center gap-2">
              <Tag size={18} style={{ color: 'var(--dash-text-muted)' }} />
              <GuideBeside guide="menu.promos" className="min-h-11 gap-4 pe-4">
                <h1 className="text-lg font-semibold">{t('common.nav.menuPromos')}</h1>
              </GuideBeside>
            </div>
            <p className="mt-1 text-xs" style={{ color: 'var(--dash-text-muted)' }}>
              {t('design.menuApp.promosSubtitle')}
            </p>
          </div>

          {branches.length > 0 && (
            <Select
              aria-label={t('design.studio.branchLabel')}
              value={String(selectedLocationId)}
              onChange={(e) => setSelectedLocationId(Number(e.target.value) || 0)}
              className="h-8 text-xs w-44"
            >
              <option value="0">{t('design.studio.defaultBranch')}</option>
              {branches.map((branch) => (
                <option key={branch.id} value={String(branch.id)}>
                  {branch.name}
                </option>
              ))}
            </Select>
          )}
        </div>

        <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
          {/* Promo Banners */}
          <section
            className="rounded-xl border p-5 space-y-4"
            style={{ background: 'var(--dash-surface)', borderColor: 'var(--dash-border)' }}
          >
            <div>
              <GuideBeside
                guide="menu.promos.banner"
                enabled={canManageBanners}
                className="min-h-11 gap-4 pe-4"
              >
                <h2 ref={bannersHeadingRef} tabIndex={-1} className="text-sm font-semibold">
                  {t('design.studio.promoBanners')}
                </h2>
              </GuideBeside>
            </div>

            <div className="space-y-2">
              {banners.map((banner, index) => {
                const name =
                  banner.title?.trim() ||
                  banner.body?.trim() ||
                  t('design.studio.bannerPlace', { place: index + 1, total: banners.length });
                return (
                  <div
                    key={banner.id}
                    className="flex items-center justify-between gap-2 rounded-lg border px-3 py-2"
                    style={{ background: 'var(--dash-card)', borderColor: 'var(--dash-border)' }}
                  >
                    <div className="min-w-0">
                      <div
                        dir="auto"
                        className="text-sm font-medium break-words text-left [[dir='rtl']_&]:text-right sm:truncate"
                      >
                        {banner.title}
                      </div>
                      {banner.body && (
                        <div
                          dir="auto"
                          className="text-xs break-words text-left [[dir='rtl']_&]:text-right sm:truncate"
                          style={{ color: 'var(--dash-text-muted)' }}
                        >
                          {banner.body}
                        </div>
                      )}
                    </div>
                    <Button
                      size="sm"
                      variant="ghost"
                      className="h-11 w-11 p-0 text-red-500 shrink-0 sm:h-7 sm:w-7"
                      aria-label={t('design.studio.deleteBanner', { title: name })}
                      onClick={(event) => {
                        if (deleteTapRest.isResting()) return;
                        deleteButtonRef.current = event.currentTarget;
                        setBannerToDelete({ id: String(banner.id), name });
                        setAskingToDelete(true);
                      }}
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </Button>
                  </div>
                );
              })}
            </div>

            <div className="space-y-2 pt-2">
              <Input
                value={bannerTitle}
                onChange={(e) => setBannerTitle(e.target.value)}
                placeholder={t('design.studio.promoBannerTitlePlaceholder')}
                className="h-9 text-sm"
              />
              <Input
                value={bannerBody}
                onChange={(e) => setBannerBody(e.target.value)}
                placeholder={t('design.studio.promoBannerBodyPlaceholder')}
                className="h-9 text-sm"
              />
              <Button
                size="sm"
                variant="outline"
                className="w-full"
                disabled={!bannerTitle.trim() || createBanner.isPending}
                onClick={() => {
                  createBanner.mutate({
                    title: bannerTitle.trim(),
                    body: bannerBody.trim(),
                    isActive: true,
                  });
                  setBannerTitle('');
                  setBannerBody('');
                }}
              >
                <Plus className="w-3.5 h-3.5 me-1.5" />
                {t('design.studio.addBanner')}
              </Button>
            </div>
          </section>

          {/* Digital Stamp Cards */}
          <section
            className="rounded-xl border p-5 space-y-4"
            style={{ background: 'var(--dash-surface)', borderColor: 'var(--dash-border)' }}
          >
            <div>
              <GuideBeside
                guide="menu.promos.stamps"
                enabled={canEffectiveAccess(access, 'menu:menus:edit')}
                className="min-h-11 gap-4 pe-4"
              >
                <h2 className="text-sm font-semibold">{t('design.sections.loyalty')}</h2>
              </GuideBeside>
            </div>

            <div className="space-y-2">
              {stampCards.map((card) => (
                <div
                  key={card.id}
                  className="flex items-center justify-between gap-2 rounded-lg border px-3 py-2"
                  style={{ background: 'var(--dash-card)', borderColor: 'var(--dash-border)' }}
                >
                  <div className="min-w-0">
                    <div
                      dir="auto"
                      className="text-sm font-medium break-words text-left [[dir='rtl']_&]:text-right sm:truncate"
                    >
                      {card.title}
                    </div>
                    <div
                      className="break-words text-xs"
                      style={{ color: 'var(--dash-text-muted)' }}
                    >
                      {card.stampsRequired} → <span dir="auto">{card.rewardLabel}</span>
                    </div>
                  </div>
                  <Badge variant={card.isActive ? 'success' : 'secondary'}>
                    {card.isActive ? t('design.studio.liveBadge') : t('design.none')}
                  </Badge>
                </div>
              ))}
            </div>

            <div className="space-y-2 pt-2">
              <Input
                value={stampTitle}
                onChange={(e) => setStampTitle(e.target.value)}
                placeholder={t('design.studio.stampTitlePlaceholder')}
                className="h-9 text-sm"
              />
              <div className="grid grid-cols-3 gap-2">
                <Input
                  type="number"
                  min={1}
                  value={stampTarget}
                  onChange={(e) => setStampTarget(e.target.value)}
                  placeholder="10"
                  className="h-9 text-sm"
                />
                <Input
                  value={stampReward}
                  onChange={(e) => setStampReward(e.target.value)}
                  placeholder={t('design.studio.stampRewardPlaceholder')}
                  className="h-9 text-sm col-span-2"
                />
              </div>
              <Button
                size="sm"
                variant="outline"
                className="w-full"
                disabled={!stampTitle.trim() || !stampReward.trim() || upsertStampCard.isPending}
                onClick={() => {
                  upsertStampCard.mutate({
                    locationId: selectedLocationId,
                    title: stampTitle.trim(),
                    stampsRequired: Math.max(1, Number(stampTarget) || 10),
                    rewardLabel: stampReward.trim(),
                  });
                  setStampTitle('');
                  setStampReward('');
                }}
              >
                <Plus className="w-3.5 h-3.5 me-1.5" />
                {t('design.studio.addStampCard')}
              </Button>
            </div>
          </section>
        </div>
      </div>

      <ConfirmDialog
        guide="menu.promos.delete"
        guideEnabled={canManageBanners}
        open={askingToDelete}
        onOpenChange={(open) => {
          setAskingToDelete(open);
          // Closing uncovers the list again, with another banner under the finger.
          deleteTapRest.start();
        }}
        title={t('design.studio.askDeleteBanner.title')}
        description={
          <>
            <span
              dir="auto"
              className="block break-words text-left font-medium text-[var(--dash-text)] [[dir='rtl']_&]:text-right"
            >
              {bannerToDelete?.name}
            </span>
            <span className="mt-1 block">{t('design.studio.askDeleteBanner.description')}</span>
          </>
        }
        cancelLabel={t('design.studio.askDeleteBanner.keep')}
        confirmLabel={t('design.studio.askDeleteBanner.confirm')}
        destructive
        guardTaps
        isLoading={deleteBanner.isPending}
        onConfirm={deleteChosenBanner}
        onCloseAutoFocus={(event) => {
          const back = deleteButtonRef.current ?? bannersHeadingRef.current;
          if (!back) return;
          event.preventDefault();
          back.focus();
        }}
      />
    </>
  );
};

export default MenuPromosPage;
