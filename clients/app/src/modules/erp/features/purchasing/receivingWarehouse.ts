/**
 * The warehouse a receipt starts on: the ERP Settings default when it is one
 * of the business's active warehouses, else the only one there is. With
 * several warehouses and no usable default it is empty, so the receiver has to
 * choose before the stock is booked.
 */
export function initialReceivingWarehouse(
  warehouseIds: readonly string[],
  settingsDefault: number | undefined
): string {
  const fromSettings = settingsDefault ? String(settingsDefault) : '';
  if (fromSettings && warehouseIds.includes(fromSettings)) return fromSettings;
  if (warehouseIds.length === 1) return warehouseIds[0] ?? '';
  return '';
}
