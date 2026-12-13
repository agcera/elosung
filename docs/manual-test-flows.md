# Manual test flows

Start: `make up`, `make db-reset`, `make seed-dev` (note the printed password, `PW` below), `make api`, `make web` → http://localhost:8081. Mail: http://localhost:8025.
Accounts: admin@example.test (Admin), manager.main@ / manager.musanze@ / manager.huye@example.test (store managers), marketer@example.test, alice@example.test (customer).
✅ = should work, ❌ = should be refused with the message shown.

## 1. Public site (signed out)
1. Open `/` → company tagline, phone, address, hours from `backend/seeds/company.json`. Switch EN/RW → texts change.
2. Catalogue → 10 products, search "cement" → Cement 50 kg. Prices hidden (`show_prices` false).
3. Quote: add Cement 50 kg qty `5`, name `Test Buyer`, phone `+250 788 000 111` → ✅ sent.
   - ❌ empty name → "name is required"; phone `abc` → "enter a phone number"; qty `0` → "quantities must be positive"; no product and no message → "choose a product or write what you need".
   - Send 6 quotes within an hour → 6th is rate-limited.

## 2. Sign-in, activation, password
1. Sign in admin@example.test / `PW` ✅. Wrong password ✅ refused; 10 wrong attempts for one account from one address → refused as rate-limited (HTTP 429) for 15 min.
2. Forgot password for admin → email in Mailpit → link → new password `short` ❌ "at least 10 characters"; `river-lamp-2027x` ✅ → sign in with it.
3. Reuse the same reset link ❌ "the link is invalid or has expired".
4. Language switch in profile (EN/RW) ✅ persists after reload.
5. Sign out → protected pages redirect to sign-in.

## 3. Users (Admin)
1. Users → New: Marketer, `Test Marketer`, `mk2@example.test`, no store ✅ → activation email → set password `copper-field-2027` → sign in ✅.
2. ❌ Store manager with no store → "store managers need exactly one store; other roles none". ❌ Marketer with a store → same.
3. ❌ Role Customer → "customers are created from customer profiles".
4. Resend activation for an active user ❌ "this account is already activated".
5. Deactivate mk2 → can no longer sign in. Deactivate yourself ❌ "you cannot deactivate your own account".
6. Sign in as manager → Users menu absent; open `/users` directly → refused.

## 4. Stores, categories, products, prices (Admin)
1. Stores: new `RUB` / `Rubavu` / `Rubavu` / Branch ✅. ❌ code `r` → "2–16 letters, digits or dashes". ❌ second Main store refused.
2. Deactivate Musanze (has stock) ❌ "move the store's stock out before deactivating it". Deactivate Rubavu (empty) ✅.
3. Categories: new `Tools` / `Ibikoresho` ✅; again `Tools` ❌ "a category with this name exists".
4. Product: Tools, SKU `TL-HAMMER`, `Hammer` / `Inyundo`, unit `pc`, price `8500`, min stock `5` ✅. ❌ price `-1` or `1.234` → "price must be positive with at most 2 decimals". ❌ min stock `-1` → "cannot be negative".
5. Upload image PNG/JPEG < 5 MB ✅ shows in catalogue. ❌ 6 MB file → "at most 5 MB"; ❌ a .txt renamed .png → "use a JPEG, PNG or WebP image". Remove image ✅.
6. Prices: Hammer new price `9000` from tomorrow ✅; ❌ date yesterday → "prices cannot be back-dated"; ❌ same date again → "a price already starts at or after this date". Edit price via product form ❌ "change prices through the price history".
7. Manager/Marketer: products visible, no edit buttons.

## 5. Suppliers, purchases, labels (Admin)
1. Supplier `Test Supplies` / `Jane` / `+250 788 300 400` ✅.
2. Purchase: Test Supplies, purchase date today, arrival today, Hammer qty `30` cost `6000` extra `200` ✅ → stock in Main.
   - ❌ no items → "add at least one item"; arrival before purchase date → "arrival cannot be before purchase"; cost `-5` → "costs cannot be negative".
3. Attach `bill.pdf` ✅, download ✅ same name; ❌ `.exe` or > 10 MB → "use a PDF, JPEG, PNG or WebP file" / "at most 10 MB". Delete attachment ✅ (admin only).
4. Labels: print 10 ✅; ❌ 0 or 1000 copies.
5. Reverse purchase (reason `Wrong supplier`) ✅ stock removed. Reverse again ❌ "only posted purchases can be reversed". Reverse a purchase whose stock was already sold/transferred ❌ (not enough stock).

## 6. Stock, transfers, adjustments
1. Stock: Main shows quantities per product and batch; low-stock items (below min) flagged.
2. Transfer (Admin): Main → Huye, Cement `10` ✅. ❌ same store both sides → "source and destination must differ"; ❌ qty above Main stock → "not enough stock in the source store"; ❌ no items.
3. Reverse transfer ✅; second time ❌.
4. Adjustment (Admin): Main, a Cement batch, `-3`, reason `Broken bags` ✅. ❌ qty `0` → "a non-zero quantity…"; ❌ larger than stock.
5. Movements list shows purchase, transfer, sale, adjustment rows.
6. Manager Huye: sees stock and transfers, cannot create transfers or adjustments.

## 7. Customers (Manager main)
1. New: `Eric Test`, `+250 788 400 500`, email `eric@example.test` ✅. ❌ no phone → "phone is required"; email `eric` → "enter a valid email address".
2. Invite → email → activate → sign in as Eric: sees own statement only.
3. Invite Alice again ❌ "this customer can already sign in". Change Alice's email ❌ "the email of an activated customer login cannot be changed here". Invite a customer with no email ❌ "add the customer's email before inviting".
4. Marketer: can view customers, cannot create or edit.

## 8. Proformas (Marketer)
1. New for Samuel Kayitare: Cement `20`, Wall paint `2` ✅ → PDF downloads with company details and validity date.
   - ❌ same product twice → "each product may appear once"; qty `0.0001` → "quantity must be positive with at most 3 decimals"; no customer → "choose a customer or register a new one"; product without price → "a product on the quote has no current price".
2. Cancel a proforma ✅; cancel again ❌ "this proforma is already cancelled".
3. Manager: can view/download, cannot create.
4. Admin Settings: validity `400` ❌ "validity must be 1–365 days"; `14` ✅ → new proformas expire in 14 days.

## 9. Sales and invoices (Manager Musanze)
1. New sale, customer Claude Mugisha, Musanze store, Double socket `5` ✅ draft. Edit qty to `6` ✅.
   - ❌ qty above store stock → "not enough stock in this store"; no items → "add at least one product"; change store on the draft → "create a new sale to sell from another store".
2. From proforma: Samuel's proforma lines → sale at quoted price ✅; ❌ qty above remaining proforma qty; price changed since quote → "confirm to continue".
3. Post: without ticking batch confirmation ❌ "confirm the goods match the allocated batches"; ticked ✅ → invoice number, PDF ✅, stock reduced.
4. Edit or delete a posted sale ❌ "only draft sales can be changed". Delete a plain draft ✅.
5. Price change between draft and posting (admin sets new price today) → post ❌ "a price changed since the draft was made; refresh the draft".
6. Reverse (Admin, reason `Wrong customer`) ✅ stock back. Reverse a sale with payments allocated ❌ "reverse the payments on this invoice first". Reverse a draft ❌.
7. Alice (customer) can open her own invoice PDF, not others'.

## 10. Discounts
1. Manager: on a draft, request `10`% reason `Bulk order` ✅. ❌ `0` or `120` → "a percentage above 0 and up to 100". Post while pending ❌ "a discount request is awaiting the admin's decision".
2. Admin → Discounts: approve ✅ → manager posts, invoice shows discount.
3. Request again, then edit the draft lines, admin approves ❌ "the sale changed since the request".
4. Reject ✅; decide again ❌ "only pending requests can be decided". Delete a draft that has requests ❌ "drafts with discount requests are kept for the record".

## 11. Payments and debts (Manager)
1. Debts: lists customers with balances (seeded: Alice, Claude, Samuel…).
2. Payment Claude, `50000`, Mobile money, ref `MM-1` ✅ → settles the oldest open invoices first; statement updates.
   - ❌ amount above debt → "the customer owes …; record at most that amount"; method `VISA` → "CASH, BANK, MOBILE_MONEY or CHEQUE"; future date → "the payment date cannot be in the future"; manual allocations not summing to amount → "allocations must add up to the payment amount".
3. Submit the same payment twice quickly (double-click) → only one recorded.
4. Attach receipt image ✅. Reverse (Admin, reason `Bounced`) ✅ debt restored; again ❌ "this payment is already reversed".
5. Customer statement PDF/list for Claude ✅; Alice sees her own via `My statement`.

## 12. Expenses
1. Admin: category `Transport` / `Ubwikorezi` ✅; duplicate ❌.
2. Manager Huye: expense Fuel `12000` `Generator fuel` today ✅. ❌ amount `0` → "a positive amount…"; tomorrow's date → "the date cannot be in the future"; empty description → "describe the expense".
3. Attach receipt ✅. Admin voids (reason `Duplicate`) ✅; void again ❌ "this expense is already voided".

## 13. Quote requests (Admin or Marketer)
1. Quote requests list shows the 3 seeded + the one from flow 1 as NEW → mark handled ✅ → filter HANDLED.
2. Manager: menu absent / refused.

## 14. Dashboard and reports
1. Dashboard for each role shows only that role's figures (manager: own store; customer: own balance).
2. Reports (Admin): sales, expenses, payments, stock, debts, profit, purchases, proformas, marketing, stores; grouping (sales: day, product, store, customer, seller), store filter.
   - ❌ start after end → "the start date is after the end date"; period > 3 years → "choose a period of at most three years".
   - Export each as xlsx and pdf ✅ opens.
3. Manager: only sales, expenses, payments, stock, debts for own store; profit etc. refused.

## 15. Settings and audit (Admin)
1. Settings: change phone, address, taglines, toggle show prices ✅ → public site updates, prices visible. ❌ email `info` → "enter a valid email address"; tagline > 200 chars → "must be at most 200 characters".
2. Audit: filter by table `sales`, action UPDATE → shows who changed what and when, including the reversals above. Audit cannot be edited.

## 16. Layout and devices
1. Repeat a few flows at phone width (≈390 px) and on iOS/Android: menus, tables, sheets, file pickers, PDF download/share.
2. Reload mid-session → still signed in (refresh token); after sign-out, Back does not show data.

## 17. Reset
`make db-reset` then `make seed-dev` → fresh data again; `make seed-dev` twice ❌ "this database already has products".
