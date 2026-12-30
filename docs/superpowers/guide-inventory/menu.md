# Menu guide inventory

Checked the English explanations against `origin/main` at `8281cdb47136cb3e983f52bf3bb2b7eb2ba9758e`.

Routes come from clients/app/src/router.tsx and shell/navigation.tsx. Sources below are relative to clients/app/src/features. The first word in each row gives the page topic under menu. Additional keys follow the page key. Reasons are a term (1), effect elsewhere (2), irreversible action (3), hidden rule (4) or a choice easily confused with another (5). Page topics cover scope, empty results and the choices named in the last column. No additional markers for self-explanatory titles, descriptions, uploads, search, paging, back, cancel, refresh or navigation. Repeated actions get one topic per action, beside an available control. Preserve all permissions and platform gates.

| Page and feature | Additional topics | Covered on the page or no separate marker |
| --- | --- | --- |
| overview menu-app/MenuOverviewPage | link (2,5) branch and public destination, numbers (4,5) catalog and review totals | Branch, live badge, copy and open. Navigation tiles and shortcuts |
| items menu/Menu and menu/Components/MenuCategories | active (2,5) visibility, categories (2,4) creation, renaming and order, remove (2,3) category confirmation | Flat groups, uncategorized items, legacy sections, edit, create and empty state |
| item menu/Components/CreateItem | category (2,5) unassigned or missing category, photo (2,5) upload versus removal, price (2,4) amount and zero, sku (2,4) creation only, stock (2,4) edit only, prep (2,4) business default and partial save | Reuse items.active on edit. Name, description, save and cancel |
| banner menu/Components/CreateBanner | link (2,4) destination, photo (2,5) selecting versus uploading | Title, body and save |
| orders orders/Orders | tabs (4,5) status buckets and pages, totals (4,5) line items and total, advance (2,3) status steps, cancel (2,3) payment restrictions, confirmation and stale status | Order details, time, customer, refresh, loading and empty state |
| links qr-codes/QrCodes | table (2,5) table destination versus general menu | Search, live URL, copy, open, setup and empty tables |
| code qr-codes/QrCode and templates | branch (2,5) table and branch, domain (2,5) verified host, style (4,5) contrast, logo and shape, download (2,4) exported content versus link | Copy and open. Caption, description, colors and size |
| studio design/Design | branch (2,3) copy and target, publish (2,5) draft including review visibility versus publish, presets (2,3,5) save, apply and remove, theme (2,5) preset changes and preview language, media (2,5) logo and cover, layout (4,5) item images and visibility, prompt (4,5) quick style actions, css (2,4) custom styling | Device preview, navigation style, typography, appearance, header, page toggles and links. No separate Caret topic |
| pages menu-app/MenuPagesPage and design/PagesEditor | about (2,5) public contacts and Arabic, gallery (2,4) add, order and remove, offers (2,4) dates, images and banners | Shared branch save and publish. Review controls hidden here |
| reviews menu-app/MenuReviewsPage | publish (2,3) immediate publication of page change, moderate (2,5) approve versus hide, delete (2,3) deletion | Branch, average, counts, filters, retry and empty state |
| promos menu-app/MenuPromosPage | banner (2,5) banner scope, delete (2,3) confirmation, stamps (2,4) reward and target | Branch, existing stamp cards and empty list |
| analytics menu-app/MenuAnalyticsPage | funnel (1,4) scans, views, carts, checkout and orders | Branch, reporting range and zero values |
| settings menu-app/MenuSettingsPage | search (2,5) also changes dietary filters, ordering (2,5) modes, table (2,5) staff and bills, capture (2,5) CRM, currency (2,4) rates, default and deletion, languages (2,4) enabled languages, translate (2,3) machine translation scope, payment (2,5) external redirect versus POS | Shared branch draft, save and publish |

/menus, /menus/items, /create-item, /create-banner, /orders, /menus/qr-codes, /menus/qr-codes/create, /menus/studio, /menus/pages, /menus/reviews, /menus/promos, /menus/analytics and /menus/settings cover the routed screens. Legacy redirects reuse the destination topics. menu/Menus has no separate route. Public menu and POS screens are outside this release.

Current Menu queries return flat items. The old nested item, category and banner controls are unreachable from that catalog. Defer them. Reuse studio.publish on Pages and Settings. Branch copy appears only on wide screens with several branches. QR targets may show tables alone. Custom domains require verification. Keep table actions inside the platform switch.
