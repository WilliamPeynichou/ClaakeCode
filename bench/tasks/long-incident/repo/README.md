# Logs of 12 March 2026

One file per service in `logs/`. The gateway receives the orders: `POST /orders` answers 201 when the order is taken.
When an order fails, the shop may send it again: the new request has its own trace and names the failed one in `retry_of`.
Every service writes a line when a new release of it starts.
