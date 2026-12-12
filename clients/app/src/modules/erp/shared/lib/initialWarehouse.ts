/**
 * The warehouse a stock form starts on (receiving, opening stock): the ERP
 * Settings default when it is one of the business's active warehouses, else
 * the only one there is. With several warehouses and no usable default it is
 * empty, so the user has to choose before stock is booked.
 */
export function initialWarehouseChoice(
  warehouseIds: readonly string[],
  settingsDefault: number | undefined
): string {
  const fromSettings = settingsDefault ? String(settingsDefault) : '';
  if (fromSettings && warehouseIds.includes(fromSettings)) return fromSettings;
  if (warehouseIds.length === 1) return warehouseIds[0] ?? '';
  return '';
}
