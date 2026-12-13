-- Profit views from the database design. Reversed sales and voided expenses are excluded;
-- "day" is the Kigali calendar date of posting.

CREATE VIEW batch_profit AS
SELECT s.id AS sale_id, s.number, s.store_id, s.customer_id, s.posted_at,
       (s.posted_at AT TIME ZONE 'Africa/Kigali')::date AS day,
       si.product_id, sb.batch_id, sb.qty,
       sb.net_revenue AS revenue,
       round(sb.qty * sb.unit_cost_snapshot, 2) AS cost,
       sb.net_revenue - round(sb.qty * sb.unit_cost_snapshot, 2) AS profit
  FROM sale_item_batches sb
  JOIN sale_items si ON si.id = sb.sale_item_id
  JOIN sales s ON s.id = si.sale_id
 WHERE s.status = 'POSTED';

CREATE VIEW store_profit AS
SELECT store_id, day, sum(revenue) AS revenue, sum(cost) AS cost, sum(profit) AS gross_profit
  FROM batch_profit
 GROUP BY store_id, day;

CREATE VIEW store_expenses AS
SELECT store_id, expense_date AS day, sum(amount) AS expenses
  FROM expenses
 WHERE status = 'POSTED'
 GROUP BY store_id, expense_date;

CREATE VIEW net_profit AS
SELECT coalesce(p.store_id, e.store_id) AS store_id, coalesce(p.day, e.day) AS day,
       coalesce(p.revenue, 0) AS revenue, coalesce(p.cost, 0) AS cost,
       coalesce(p.gross_profit, 0) AS gross_profit, coalesce(e.expenses, 0) AS expenses,
       coalesce(p.gross_profit, 0) - coalesce(e.expenses, 0) AS net_profit
  FROM store_profit p
  FULL JOIN store_expenses e ON e.store_id = p.store_id AND e.day = p.day;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'elosung_app') THEN
        GRANT SELECT ON batch_profit, store_profit, store_expenses, net_profit TO elosung_app;
    END IF;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'elosung_readonly') THEN
        GRANT SELECT ON batch_profit, store_profit, store_expenses, net_profit TO elosung_readonly;
    END IF;
END $$;
