import React, { useId, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { HelmetContainer } from '@voxire/components';
import { canEffectiveAccess, canEffectiveAccessBusinessWide } from '@voxire/permissions';
import { AlertTriangle, Boxes, Loader2, MapPin, Pencil, Power, RotateCcw } from 'lucide-react';
import type { Warehouse } from '@voxire/voxie/erp/warehouse/v1/types';
import type { Location } from '@voxire/voxie/pos/location/v1/types';
import { ConfirmDialog } from '../../../../../shared/components/dash/ConfirmDialog';
import { PageHeader } from '../../../../../shared/components/dash/PageHeader';
import {
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  Input,
  Label,
  Select,
} from '../../../../../shared/components/ui';
import {
  locationErrorStatus,
  useBusinessLocations,
  useCreateLocation,
  useStockWarehouses,
  useUpdateLocation,
  type LocationFields,
} from '../../../../../shared/hooks/queries/useBusinessLocations';
import { useUserStore } from '../../../../../shared/stores/userStore';

const TOUCH = 'min-h-11 min-w-11';
const FIELD = 'h-11 text-base sm:text-sm';

/** The widest values the server stores, in characters. */
const MAX_NAME = 255;
const MAX_ADDRESS = 1000;
const MAX_PHONE = 50;

type Problem = 'nameRequired' | 'nameTooLong' | 'addressTooLong' | 'phoneTooLong';
type Failure = 'limit' | 'forbidden' | 'notFound' | 'invalid' | 'warehouse' | 'failed';

const length = (value: string): number => [...value].length;

/** The first thing wrong with what was typed, checked as the server checks it. */
export function locationProblem(fields: LocationFields): Problem | null {
  const name = fields.name.trim();
  if (!name) return 'nameRequired';
  if (length(name) > MAX_NAME) return 'nameTooLong';
  if (length(fields.address.trim()) > MAX_ADDRESS) return 'addressTooLong';
  if (length(fields.phone.trim()) > MAX_PHONE) return 'phoneTooLong';
  return null;
}

/** Whether the server refused the chosen warehouse (closed, deleted or not this business's). */
const refusedWarehouse = (error: unknown): boolean => {
  const body =
    typeof error === 'object' && error !== null && 'body' in error ? error.body : undefined;
  return typeof body === 'string' && /warehouse/i.test(body);
};

function failureOf(error: unknown): Failure {
  const status = locationErrorStatus(error);
  if ((status === 400 || status === 404) && refusedWarehouse(error)) return 'warehouse';
  switch (status) {
    case 402:
      return 'limit';
    case 403:
      return 'forbidden';
    case 404:
      return 'notFound';
    case 400:
      return 'invalid';
    default:
      return 'failed';
  }
}

const trimmed = (fields: LocationFields): LocationFields => ({
  ...fields,
  name: fields.name.trim(),
  address: fields.address.trim(),
  phone: fields.phone.trim(),
});

const AUTOMATIC = '0';

/** A warehouse name kept whole inside the sentence around it, in Arabic too. */
const isolate = (name: string): string => `\u2068${name}\u2069`;

const linkedWarehouse = (location: Location): string => location.warehouseId ?? AUTOMATIC;

const fieldsOf = (location: Location): LocationFields => ({
  name: location.name ?? '',
  address: location.address ?? '',
  phone: location.phone ?? '',
});

const EMPTY: LocationFields = { name: '', address: '', phone: '' };

interface LocationFormProps {
  initial: LocationFields;
  /** Offered as where POS sales take stock from; left out when they cannot be read. */
  warehouses?: Warehouse[];
  submitLabel: string;
  pending: boolean;
  failure: Failure | null;
  onSubmit: (fields: LocationFields) => void;
  onCancel?: () => void;
}

const LocationForm: React.FC<LocationFormProps> = ({
  initial,
  warehouses,
  submitLabel,
  pending,
  failure,
  onSubmit,
  onCancel,
}) => {
  const { t } = useTranslation();
  const id = useId();
  const [fields, setFields] = useState(initial);
  const [problem, setProblem] = useState<Problem | null>(null);
  const problemId = `${id}-problem`;
  const failureId = `${id}-failure`;

  const change =
    (field: keyof LocationFields) =>
    (event: React.ChangeEvent<HTMLInputElement | HTMLSelectElement>): void => {
      setFields((current) => ({ ...current, [field]: event.target.value }));
      setProblem(null);
    };
  const chosen = fields.warehouseId ?? AUTOMATIC;
  const offered = (warehouses ?? []).filter((warehouse) => warehouse.isActive === true);
  // A linked warehouse that was closed or deleted stays visible until another is chosen.
  const stale =
    chosen !== AUTOMATIC && !offered.some((warehouse) => warehouse.id === chosen)
      ? (warehouses ?? []).find((warehouse) => warehouse.id === chosen)
      : undefined;

  const submit = (event: React.FormEvent): void => {
    event.preventDefault();
    const found = locationProblem(fields);
    setProblem(found);
    if (!found) onSubmit(trimmed(fields));
  };

  const describedBy = [problem ? problemId : '', failure ? failureId : '']
    .filter(Boolean)
    .join(' ');

  return (
    <form className="space-y-3" onSubmit={submit} noValidate>
      <div className="grid gap-3 sm:grid-cols-2">
        <div className="space-y-1 sm:col-span-2">
          <Label htmlFor={`${id}-name`}>{t('settings.locations.name')}</Label>
          <Input
            id={`${id}-name`}
            className={FIELD}
            value={fields.name}
            placeholder={t('settings.locations.namePlaceholder')}
            aria-invalid={problem === 'nameRequired' || problem === 'nameTooLong'}
            aria-describedby={describedBy || undefined}
            onChange={change('name')}
          />
        </div>
        <div className="space-y-1">
          <Label htmlFor={`${id}-address`}>{t('settings.locations.address')}</Label>
          <Input
            id={`${id}-address`}
            className={FIELD}
            value={fields.address}
            aria-invalid={problem === 'addressTooLong'}
            aria-describedby={describedBy || undefined}
            onChange={change('address')}
          />
        </div>
        <div className="space-y-1">
          <Label htmlFor={`${id}-phone`}>{t('settings.locations.phone')}</Label>
          <Input
            id={`${id}-phone`}
            type="tel"
            className={FIELD}
            value={fields.phone}
            aria-invalid={problem === 'phoneTooLong'}
            aria-describedby={describedBy || undefined}
            onChange={change('phone')}
          />
        </div>
        {warehouses ? (
          <div className="space-y-1 sm:col-span-2 has-[button]:pt-1">
            <Label htmlFor={`${id}-warehouse`} guide="hub.locations.stock">
              {t('settings.locations.stockFrom')}
            </Label>
            <Select
              id={`${id}-warehouse`}
              className={FIELD}
              value={chosen}
              aria-describedby={`${id}-warehouse-help`}
              onChange={change('warehouseId')}
            >
              <option value={AUTOMATIC}>{t('settings.locations.stockAutomatic')}</option>
              {offered.map((warehouse) => (
                <option key={warehouse.id} value={warehouse.id}>
                  {warehouse.name}
                </option>
              ))}
              {chosen !== AUTOMATIC && !offered.some((warehouse) => warehouse.id === chosen) ? (
                <option value={chosen}>
                  {stale?.name
                    ? t('settings.locations.stockInactive', { name: isolate(stale.name) })
                    : t('settings.locations.stockMissing')}
                </option>
              ) : null}
            </Select>
            <p
              id={`${id}-warehouse-help`}
              className="text-sm"
              style={{ color: 'var(--dash-text-muted)' }}
            >
              {t('settings.locations.stockHelp')}
            </p>
          </div>
        ) : null}
      </div>
      {problem ? (
        <p id={problemId} role="alert" className="text-sm text-destructive">
          {t(`settings.locations.problems.${problem}`)}
        </p>
      ) : null}
      {failure ? (
        <p id={failureId} role="alert" className="text-sm text-destructive">
          {t(`settings.locations.errors.${failure}`)}
        </p>
      ) : null}
      <div className="flex flex-wrap gap-2">
        <Button type="submit" className={TOUCH} disabled={pending}>
          {pending ? <Loader2 className="animate-spin" aria-hidden /> : null}
          {submitLabel}
        </Button>
        {onCancel ? (
          <Button
            type="button"
            variant="ghost"
            className={TOUCH}
            disabled={pending}
            onClick={onCancel}
          >
            {t('settings.locations.cancel')}
          </Button>
        ) : null}
      </div>
    </form>
  );
};

const AddLocation: React.FC<{ warehouses?: Warehouse[] }> = ({ warehouses }) => {
  const { t } = useTranslation();
  const create = useCreateLocation();
  const [failure, setFailure] = useState<Failure | null>(null);
  // A new form after each location added, so its fields start empty again.
  const [round, setRound] = useState(0);

  return (
    <Card role="region" aria-labelledby="locations-add-title">
      <CardHeader>
        <CardTitle id="locations-add-title">{t('settings.locations.addTitle')}</CardTitle>
        <CardDescription>{t('settings.locations.addDescription')}</CardDescription>
      </CardHeader>
      <CardContent>
        <LocationForm
          key={round}
          initial={warehouses ? { ...EMPTY, warehouseId: AUTOMATIC } : EMPTY}
          warehouses={warehouses}
          submitLabel={t('settings.locations.add')}
          pending={create.isPending}
          failure={failure}
          onSubmit={(fields) => {
            setFailure(null);
            create.mutate(fields, {
              onSuccess: () => {
                setRound((value) => value + 1);
                toast.success(t('settings.locations.added'));
              },
              onError: (error) => setFailure(failureOf(error)),
            });
          }}
        />
      </CardContent>
    </Card>
  );
};

interface LocationRowProps {
  location: Location;
  canManage: boolean;
  warehouses?: Warehouse[];
}

/** Where POS sales here take stock from now, or a warning when that is no warehouse. */
const StockSource: React.FC<{ location: Location; warehouses: Warehouse[] }> = ({
  location,
  warehouses,
}) => {
  const { t } = useTranslation();
  if (warehouses.length === 0) return null;
  const source = warehouses.find((warehouse) => warehouse.id === location.stockWarehouseId);
  if (!source) {
    return (
      <p className="flex items-start gap-1.5 text-sm text-amber-600 dark:text-amber-400">
        <AlertTriangle size={16} className="mt-0.5 shrink-0" aria-hidden />
        <span>{t('settings.locations.stockNone')}</span>
      </p>
    );
  }
  const key =
    linkedWarehouse(location) === AUTOMATIC
      ? 'settings.locations.stockFromAutomatic'
      : 'settings.locations.stockFromChosen';
  return (
    <p
      className="flex items-start gap-1.5 break-words text-sm"
      style={{ color: 'var(--dash-text-muted)' }}
    >
      <Boxes size={16} className="mt-0.5 shrink-0" aria-hidden />
      <span>{t(key, { name: isolate(source.name ?? '') })}</span>
    </p>
  );
};

const LocationRow: React.FC<LocationRowProps> = ({ location, canManage, warehouses }) => {
  const { t } = useTranslation();
  const update = useUpdateLocation();
  const [editing, setEditing] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [failure, setFailure] = useState<Failure | null>(null);
  const id = location.id ?? '';
  const name = location.name ?? '';
  // The answer leaves `is_active` out when it is false.
  const active = location.isActive === true;

  if (editing) {
    return (
      <li className="py-3">
        <LocationForm
          // The stored link rides along even before the warehouse list loads, so a select that
          // appears later shows it instead of Automatic.
          initial={
            location.warehouseId && location.warehouseId !== AUTOMATIC
              ? { ...fieldsOf(location), warehouseId: location.warehouseId }
              : fieldsOf(location)
          }
          warehouses={warehouses}
          submitLabel={t('settings.locations.save')}
          pending={update.isPending}
          failure={failure}
          onCancel={() => {
            setEditing(false);
            setFailure(null);
          }}
          onSubmit={(fields) => {
            setFailure(null);
            update.mutate(
              { id, fields, isActive: active },
              {
                onSuccess: () => {
                  setEditing(false);
                  toast.success(t('settings.locations.saved'));
                },
                onError: (error) => setFailure(failureOf(error)),
              }
            );
          }}
        />
      </li>
    );
  }

  const toggle = (): void => {
    setFailure(null);
    update.mutate(
      { id, fields: fieldsOf(location), isActive: !active },
      {
        onSuccess: () =>
          toast.success(
            t(active ? 'settings.locations.deactivated' : 'settings.locations.reactivated')
          ),
        onError: (error) => setFailure(failureOf(error)),
      }
    );
  };

  return (
    <li className="flex flex-col gap-2 py-3 sm:flex-row sm:items-start">
      <div className="min-w-0 flex-1 space-y-1">
        <div className="flex flex-wrap items-center gap-2">
          <MapPin size={16} aria-hidden />
          <span className="break-words font-medium">{name}</span>
          <Badge variant={active ? 'default' : 'outline'}>
            {t(active ? 'settings.locations.active' : 'settings.locations.inactive')}
          </Badge>
        </div>
        {location.address ? (
          <p className="break-words text-sm" style={{ color: 'var(--dash-text-muted)' }}>
            {location.address}
          </p>
        ) : null}
        {location.phone ? (
          <p className="text-sm" dir="ltr" style={{ color: 'var(--dash-text-muted)' }}>
            {location.phone}
          </p>
        ) : null}
        {warehouses ? <StockSource location={location} warehouses={warehouses} /> : null}
        {failure ? (
          <p role="alert" className="text-sm text-destructive">
            {t(`settings.locations.errors.${failure}`)}
          </p>
        ) : null}
      </div>
      {canManage ? (
        <div className="flex shrink-0 flex-wrap gap-2">
          <Button
            variant="outline"
            size="sm"
            className={TOUCH}
            aria-label={t('settings.locations.editNamed', { name })}
            disabled={update.isPending}
            onClick={() => {
              setFailure(null);
              setEditing(true);
            }}
          >
            <Pencil aria-hidden />
            {t('settings.locations.edit')}
          </Button>
          <Button
            variant="ghost"
            size="sm"
            className={TOUCH}
            aria-label={t(
              active ? 'settings.locations.deactivateNamed' : 'settings.locations.reactivateNamed',
              { name }
            )}
            disabled={update.isPending}
            onClick={() => (active ? setConfirming(true) : toggle())}
          >
            {update.isPending ? (
              <Loader2 className="animate-spin" aria-hidden />
            ) : active ? (
              <Power aria-hidden />
            ) : (
              <RotateCcw aria-hidden />
            )}
            {t(active ? 'settings.locations.deactivate' : 'settings.locations.reactivate')}
          </Button>
        </div>
      ) : null}
      <ConfirmDialog
        guide="hub.locations.status"
        open={confirming}
        onOpenChange={setConfirming}
        title={t('settings.locations.deactivateTitle', { name })}
        description={t('settings.locations.deactivateDescription')}
        confirmLabel={t('settings.locations.deactivate')}
        cancelLabel={t('settings.locations.cancel')}
        destructive
        onConfirm={toggle}
      />
    </li>
  );
};

const LocationList: React.FC<{ canManage: boolean; warehouses?: Warehouse[] }> = ({
  canManage,
  warehouses,
}) => {
  const { t } = useTranslation();
  const locations = useBusinessLocations();

  let content: React.ReactNode;
  if (locations.isLoading) {
    content = (
      <div className="flex items-center justify-center py-8" role="status">
        <Loader2 size={20} className="animate-spin" aria-hidden />
        <span className="sr-only">{t('settings.locations.loading')}</span>
      </div>
    );
  } else if (locations.isError || !locations.data) {
    content = (
      <>
        <p role="alert">{t('settings.locations.loadFailed')}</p>
        <Button
          variant="outline"
          className={`mt-4 ${TOUCH}`}
          onClick={() => void locations.refetch()}
        >
          {t('settings.locations.retry')}
        </Button>
      </>
    );
  } else if (locations.data.length === 0) {
    content = (
      <p className="text-sm" style={{ color: 'var(--dash-text-dim)' }}>
        {t('settings.locations.empty')}
      </p>
    );
  } else {
    content = (
      <ul className="divide-y divide-[var(--dash-border)]">
        {locations.data.map((location) => (
          <LocationRow
            key={location.id}
            location={location}
            canManage={canManage}
            warehouses={warehouses}
          />
        ))}
      </ul>
    );
  }

  return (
    <Card role="region" aria-labelledby="locations-list-title">
      <CardHeader>
        <CardTitle id="locations-list-title">{t('settings.locations.listTitle')}</CardTitle>
      </CardHeader>
      <CardContent>{content}</CardContent>
    </Card>
  );
};

/** Settings > Business > Locations: the business's places, for every app. */
const Locations: React.FC = () => {
  const { t } = useTranslation();
  const access = useUserStore((state) => state.user?.effectiveAccess);
  // The same rule as the server: the owner, admins, and POS managers for the whole business.
  // A POS manager limited to some locations is refused there, so gets the read-only list.
  const isBusinessAdmin = access?.isOwner === true || access?.isAdmin === true;
  const canManage =
    isBusinessAdmin || canEffectiveAccessBusinessWide(access, 'pos:employees:manage', 'pos');
  // Choosing a location's warehouse also needs ERP warehouse management, as on the server, and
  // is offered only when ERP can list the warehouses.
  const canChooseWarehouse =
    canManage && (isBusinessAdmin || canEffectiveAccess(access, 'erp:warehouses:manage', 'erp'));
  const warehouses = useStockWarehouses(canChooseWarehouse).data;

  return (
    <>
      <HelmetContainer title={`${t('common.nav.locations')} · rtylr`} />
      <div className="portal-management-page space-y-6">
        <PageHeader
          guide="hub.locations"
          title={t('common.nav.locations')}
          description={t('settings.locations.description')}
        />
        {canManage ? (
          <AddLocation warehouses={warehouses} />
        ) : (
          <p className="text-sm" style={{ color: 'var(--dash-text-dim)' }}>
            {t('settings.locations.readOnly')}
          </p>
        )}
        <LocationList canManage={canManage} warehouses={warehouses} />
      </div>
    </>
  );
};

export default Locations;
