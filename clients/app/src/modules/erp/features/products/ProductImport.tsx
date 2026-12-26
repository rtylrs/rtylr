import ImportCSV from '../../shared/components/ImportCSV';
import { importProducts } from './importProducts';
import { useCreateProduct } from './useProducts';

export default function ProductImport() {
  const createProduct = useCreateProduct();
  return (
    <ImportCSV
      onImport={(rows) => importProducts(rows, (input) => createProduct.mutateAsync(input))}
      expectedColumns={[
        'name',
        'sku',
        'category_id',
        'supplier_id',
        'barcode',
        'description',
        'unit',
        'stock_quantity',
        'cost_price',
        'sale_price',
      ]}
    />
  );
}
