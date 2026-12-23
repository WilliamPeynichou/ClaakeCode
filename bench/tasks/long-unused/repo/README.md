# Desk

The application starts from `desk/main.py`. A function is used when one of these leads to it, directly or through other used functions:

- the body of `desk/main.py`;
- a name in `jobs.json`, started by the scheduler;
- an event in `events.txt`: `desk/hooks.py` calls `on_<event>` in every module that has one;
- an entry of `menu.json`: `desk/menu.py` calls the function registered under this name with `@register`.
