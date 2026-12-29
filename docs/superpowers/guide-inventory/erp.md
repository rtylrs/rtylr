# Operations guide inventory

Checked the English explanations against `origin/main` at `13414ccd483a75b1f1aa94708aae78537098097f`.

Routes and feature sources are relative to `clients/app/src/modules/erp`. Check `routes.tsx` and the settings routes. Each first column names the page topic and its feature file under `features/`. C means `shared/components/`. Each extra topic is a product term (1), effect elsewhere (2), hard to reverse (3), hidden rule (4) or easily confused choice (5).

Use one marker beside each page title, with dialog topics only when open. Keep the same permission checks as the control. Cover repeated actions once at a heading or in the page explanation. Exclude navigation, breadcrumbs, search, filters, view switches, pagination, print icons, refresh, retry, Save, Cancel, Close, plain names, contact details, notes and repeated rows. Empty states use the same forms as populated lists. No markers for redirects, unavailable records, loaders, shortcut overlays or error messages.

| Page and source | Extra topics | Covered together or omitted |
| --- | --- | --- |
| dashboard dashboard/Dashboard | attention (5) low versus critical | Cost basis already labelled. Supplier totals, orders, activity and top categories on page. Shared product dialog |
| inventory inventory/Inventory and StockLocationBreakdown | locations (1,5) warehouse versus POS branch and unassigned | Search and paging. Shared import and product dialogs |
| products products/Products, ProductImport, C ImportCSV, BulkActionBar | import (3,4) CSV, repeated SKUs and partial results, selection (3) immediate bulk deletion, only with delete permission | All matching products versus selected rows on current page. Explain on page. No archive or bulk edit unless wired |
| product products/ProductDetail, C QuickStockAdjust and ConfirmModal, products/components/RecipeCard and VariantMatrix | adjust (2,3) changes by warehouse, matrix (1,3) combinations and removals, delete (3) confirmation | Skip RecipeCard while app.pos.register is off. Margin and stock activity on page. Edit uses shared product dialog |
| item C QuickAddProductModal and UnitSelector | image (2) immediate upload, pricing (4) cost, sale price, currency, tax, compare price and margin, stock (2,4) opening balance and warehouse, thresholds (5) low stock versus reorder, tracking (2) active, tracking and supplies, logistics (4) units, HS code and lead time, backorder (1,2) | Shared create and edit dialog. Cover SKU, units and unsaved attributes on dialog. Exclude plain description |
| categories categories/Categories, C ConfirmModal | delete (3) | Adding and renaming on page |
| brands brands/Brands, C ConfirmModal | delete (3) | Adding on page |
| warehouses warehouses/Warehouses, C ConfirmModal | capacity (4) capacity and manager, delete (3) | Default versus inactive on page |
| transfers stock-transfers/StockTransfers | draft (2,4) source, destination and quantities, receive (2,3) only with an eligible row and transfer permission | Status on page, product lookup and add row omitted |
| stock-takes stock-takes/StockTakes | scope (4) warehouse selection, count (4,5) expected, counted, variance and completion with approval access | Do not repeat per line |
| alerts low-stock-alerts/LowStockAlerts | | Explain threshold and inventory link on page |
| receiving purchasing/Receiving | warehouse (2,4) stock destination, quantities (4,5) cumulative versus expected and zero versus unspecified, complete (2,3) receipt | Order selection and closed orders on page |
| reorder reorder/Reorder | | Explain daily usage, lead time, suggested quantity and confidence together |
| price-lists price-lists/PriceLists | default (2,4) currency and default choice | Name omitted |
| variants variants/Variants | create (4,5) parent, SKU, price and initial stock, cost and attribute defaults | Contrast standalone variant with matrix |
| barcodes barcodes/Barcodes and C BarcodeSvg | | Explain selection, copies and output on page |
| expiry expiry/Expiry | | No batches returned. Warn that dates must be checked separately |
| valuation valuation/Valuation | | Explain basis, totals and breakdown on page |
| purchasing purchasing/Purchasing and PurchaseOrderLineFields | draft (4) PO number, supplier, units and costs | Export, printing, empty catalog and order states on page |
| order purchasing/PurchaseOrderDetail, PurchaseOrderActions, PurchaseOrderHistory, PurchaseOrderLinesEditor | edit (2,4) draft lines, approve (2,3) decision, send (2,5) status versus supplier communication, receive (2,5) receiving link | Location, tax, totals, dates and history on page. Only show each decision in its eligible state with permission. Reuse at list level without row markers |
| suppliers suppliers/Suppliers, C SupplierScorecard and SupplierBillHistory | history (5) bills versus expenses while scorecards are open | Scorecard contact details and terms, creation fields, export and active count on page |
| settings settings/Settings | defaults (2,4) currency and tax, warehouse (2) default selection, threshold (4) product versus business value, notifications (2) low stock and expiry | Settings route only, no duplicate at redirect |
