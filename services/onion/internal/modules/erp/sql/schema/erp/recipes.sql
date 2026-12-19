-- A recipe lists the ingredients one unit of a product is made of, so a sale
-- or waste of the product takes its ingredients out of stock instead. Saving
-- a recipe adds a version and never changes an earlier one; the highest
-- version is the current recipe, and a version with no lines means the
-- product has no recipe.

CREATE TABLE IF NOT EXISTS `erp_recipes` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `product_id` bigint NOT NULL,
  `version` int NOT NULL,
  `created_by` bigint NOT NULL,
  `created_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_erp_recipes_business_product_version` (`business_id`,`product_id`,`version`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- quantity is in the ingredient's own unit for one unit of the product, with
-- the stock ledger's three decimals.
CREATE TABLE IF NOT EXISTS `erp_recipe_lines` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `recipe_id` bigint NOT NULL,
  `ingredient_product_id` bigint NOT NULL,
  `quantity` decimal(14,3) NOT NULL,
  `position` int NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_erp_recipe_lines_recipe_ingredient` (`recipe_id`,`ingredient_product_id`),
  KEY `idx_erp_recipe_lines_business_recipe` (`business_id`,`recipe_id`,`position`),
  KEY `idx_erp_recipe_lines_business_ingredient` (`business_id`,`ingredient_product_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
