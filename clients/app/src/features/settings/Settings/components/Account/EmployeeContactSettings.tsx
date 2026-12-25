import React, { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import { GuideMarker } from '@voxire/guide';
import { hrStaffClient } from '../../../../../shared/lib/clients';
import { useUserStore } from '../../../../../shared/stores/userStore';
import {
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  Input,
  Label,
} from '../../../../../shared/components/ui';

interface ContactFields {
  phone: string;
  address: string;
  emergencyContactName: string;
  emergencyContactPhone: string;
}

const EMPTY_CONTACT: ContactFields = {
  phone: '',
  address: '',
  emergencyContactName: '',
  emergencyContactPhone: '',
};

const EmployeeContactSettings: React.FC = () => {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const businessId = useUserStore((s) => s.user?.businessId);
  const [form, setForm] = useState<ContactFields>(EMPTY_CONTACT);
  const [isDirty, setIsDirty] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);

  const queryKey = ['hr', 'my-contact', String(businessId ?? '')] as const;

  const { data } = useQuery({
    queryKey,
    enabled: Boolean(businessId),
    queryFn: () => hrStaffClient.getMyContact({}),
  });

  useEffect(() => {
    if (!data?.hasRecord) {
      setForm(EMPTY_CONTACT);
      setIsDirty(false);
      setSaveError(null);
      return;
    }
    setForm({
      phone: data.phone ?? '',
      address: data.address ?? '',
      emergencyContactName: data.emergencyContactName ?? '',
      emergencyContactPhone: data.emergencyContactPhone ?? '',
    });
    setIsDirty(false);
    setSaveError(null);
  }, [
    data?.hasRecord,
    data?.phone,
    data?.address,
    data?.emergencyContactName,
    data?.emergencyContactPhone,
  ]);

  const updateContact = useMutation({
    mutationFn: () =>
      hrStaffClient.updateMyContact({
        phone: form.phone.trim(),
        address: form.address.trim(),
        emergencyContactName: form.emergencyContactName.trim(),
        emergencyContactPhone: form.emergencyContactPhone.trim(),
      }),
    onMutate: () => {
      setSaveError(null);
    },
    onSuccess: (saved) => {
      const next: ContactFields = {
        phone: saved.phone ?? '',
        address: saved.address ?? '',
        emergencyContactName: saved.emergencyContactName ?? '',
        emergencyContactPhone: saved.emergencyContactPhone ?? '',
      };
      setForm(next);
      setIsDirty(false);
      queryClient.setQueryData(queryKey, {
        hasRecord: true,
        ...next,
      });
      void queryClient.invalidateQueries({ queryKey: ['hr', 'staff'] });
      void queryClient.invalidateQueries({ queryKey: ['hr', 'my-employee-id'] });
      toast.success(t('settings.accountPage.hrContactSaved'));
    },
    onError: () => {
      const message = t('settings.accountPage.hrContactSaveFailed');
      setSaveError(message);
      toast.error(message);
    },
  });

  if (!businessId || !data?.hasRecord) {
    return null;
  }

  const handleChange = (field: keyof ContactFields) => (e: React.ChangeEvent<HTMLInputElement>) => {
    setForm((prev) => ({ ...prev, [field]: e.target.value }));
    setIsDirty(true);
    setSaveError(null);
  };

  const handleCancel = () => {
    setForm({
      phone: data.phone ?? '',
      address: data.address ?? '',
      emergencyContactName: data.emergencyContactName ?? '',
      emergencyContactPhone: data.emergencyContactPhone ?? '',
    });
    setIsDirty(false);
    setSaveError(null);
  };

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    updateContact.mutate();
  };

  return (
    <Card>
      <CardHeader>
        <div className="flex items-center gap-2">
          <CardTitle>{t('settings.accountPage.hrContactTitle')}</CardTitle>
          <GuideMarker topic="hub.account.contact" />
        </div>
        <CardDescription>{t('settings.accountPage.hrContactDescription')}</CardDescription>
      </CardHeader>
      <CardContent className="pt-0">
        <form onSubmit={handleSubmit} className="space-y-4">
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <div className="space-y-1.5">
              <Label htmlFor="hr-phone" guide="hub.account.phone">
                {t('settings.accountPage.phone')}
              </Label>
              <Input
                id="hr-phone"
                name="phone"
                type="tel"
                maxLength={50}
                value={form.phone}
                onChange={handleChange('phone')}
                disabled={updateContact.isPending}
              />
            </div>
            <div className="space-y-1.5">
              <Label htmlFor="hr-address" guide="hub.account.address">
                {t('settings.accountPage.address')}
              </Label>
              <Input
                id="hr-address"
                name="address"
                maxLength={1000}
                value={form.address}
                onChange={handleChange('address')}
                disabled={updateContact.isPending}
              />
            </div>
            <div className="space-y-1.5">
              <Label htmlFor="hr-emergency-contact-name" guide="hub.account.emergency-contact-name">
                {t('settings.accountPage.emergencyContactName')}
              </Label>
              <Input
                id="hr-emergency-contact-name"
                name="emergencyContactName"
                maxLength={200}
                value={form.emergencyContactName}
                onChange={handleChange('emergencyContactName')}
                disabled={updateContact.isPending}
              />
            </div>
            <div className="space-y-1.5">
              <Label
                htmlFor="hr-emergency-contact-phone"
                guide="hub.account.emergency-contact-phone"
              >
                {t('settings.accountPage.emergencyContactPhone')}
              </Label>
              <Input
                id="hr-emergency-contact-phone"
                name="emergencyContactPhone"
                type="tel"
                maxLength={50}
                value={form.emergencyContactPhone}
                onChange={handleChange('emergencyContactPhone')}
                disabled={updateContact.isPending}
              />
            </div>
          </div>
          {saveError && (
            <p role="alert" className="text-sm text-red-600">
              {saveError}
            </p>
          )}
          <div className="flex justify-end gap-2 pt-1">
            <Button
              type="button"
              variant="outline"
              onClick={handleCancel}
              disabled={!isDirty || updateContact.isPending}
            >
              {t('common.cancel', 'Cancel')}
            </Button>
            <Button type="submit" disabled={!isDirty || updateContact.isPending}>
              {updateContact.isPending
                ? t('common.saving', 'Saving…')
                : t('common.saveChanges', 'Save changes')}
            </Button>
          </div>
        </form>
      </CardContent>
    </Card>
  );
};

export default EmployeeContactSettings;
