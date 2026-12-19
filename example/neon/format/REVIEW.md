# Mock PR · Model two connection paths and their failure cases

This fictional review tests how changes to the [candidate format](README.md) read in Git. The files in this directory show the result after all six commits. Each patch below starts from the previous result. Paths are relative to this directory.

The starting model has one client, one Proxy instance and a pooled connection to one compute. The second client and shard, the routing change and the rejected login are invented test cases. The final commit exercises a separate historical example from [M1](../SOURCES.md#m1--websocket-migration).

## 1 · feat(model): add a second shard sharing the same compute

Both instances reuse the same Proxy definition. The author typed the second instance by hand. It has no generated ID yet. The near-duplicate flow is a deliberate stress test for reuse.

```diff
--- a/system.kdl
+++ b/system.kdl
@@ -13,2 +13,10 @@@
 edge socket-a app-a.ws proxy-a.ws
 edge session-a proxy-a.pooled db.pooled
+
+component app-b template=driver
+component proxy-b template=proxy {
+    attributes application=proxy shard=b
+}
+
+edge socket-b app-b.ws proxy-b.ws
+edge session-b proxy-b.pooled db.pooled
```

```diff
--- a/flows.kdl
+++ b/flows.kdl
@@ -9,2 +9,11 @@@
     step db.assign
 }
+
+flow shard-b "Open a session on shard B" {
+    step socket-b
+    step proxy-b.tunnel
+    step proxy-b.login
+    step proxy-b.connect
+    step session-b
+    step db.assign
+}
```

## 2 · feat(routing): bypass PgBouncer on shard B

Only the B connection changes. Its destination is now the direct input, so the next step inside Compute disappears. Leaving that step behind would produce a broken path even though every name still resolves.

```diff
--- a/system.kdl
+++ b/system.kdl
@@ -21,2 +21,2 @@@
 edge socket-b app-b.ws proxy-b.ws
-edge session-b proxy-b.pooled db.pooled
+edge session-b proxy-b.direct db.direct
```

```diff
--- a/flows.kdl
+++ b/flows.kdl
@@ -16,4 +16,3 @@@
     step proxy-b.connect
     step session-b
-    step db.assign
 }
```

## 3 · feat(flows): show a rejected login before compute access

The example shares the successful path up to and including the login attempt. It stops there, before the connector or database participates.

```diff
--- a/flows.kdl
+++ b/flows.kdl
@@ -17,2 +17,7 @@@
     step session-b
 }
+
+flow rejected "Reject a login on shard A" {
+    follow pooled through=proxy-a.login
+    stop "Authentication failed"
+}
```

## 4 · layout: move the connector closer to PgBouncer

The editor moves one child 52 units right. The enclosing Proxy, the shared compute and all routes stay put.

```diff
--- a/layouts.kdl
+++ b/layouts.kdl
@@ -9,5 +9,5 @@@
     place db 920 80
     // Coordinates below are relative to the parent.
-    place proxy-a.connector 410 100
+    place proxy-a.connector 462 100
     place db.pool 40 100
 }
```

## 5 · docs(migration): record the integrated WebSocket checkpoint

The second checkpoint is a complete snapshot. The Git patch contains only additions. The architecture diff would also show a removed bridge, a removed forwarding edge, a new input and a retargeted socket edge.

```diff
--- a/migration.kdl
+++ b/migration.kdl
@@ -10,3 +10,10 @@@
         edge forward bridge.tcp proxy.tcp
     }
+
+    checkpoint integrated "Integrated WebSocket listener" {
+        component driver "Driver" { out ws }
+        component proxy "Postgres proxy" { in tcp ws }
+
+        edge socket driver.ws proxy.ws
+    }
 }
```

## 6 · refactor(flows): share the Proxy session path

Move the three internal steps into the template. Each use expands in the scope of its instance. The two destinations stay explicit. The rejection example still ends at proxy-a.login because it refers to the expanded steps.

```diff
--- a/proxy.kdl
+++ b/proxy.kdl
@@ -28,3 +28,9 @@@
     wire connector.pooled self.pooled
     wire connector.direct self.direct
+
+    path establish {
+        step tunnel
+        step login
+        step connect
+    }
 }
```

```diff
--- a/flows.kdl
+++ b/flows.kdl
@@ -3,7 +3,5 @@@
 flow pooled "Open a pooled session" {
     step socket-a
-    step proxy-a.tunnel
-    step proxy-a.login
-    step proxy-a.connect
+    use proxy-a.establish
     step session-a
     step db.assign
@@ -12,7 +10,5 @@@
 flow shard-b "Open a session on shard B" {
     step socket-b
-    step proxy-b.tunnel
-    step proxy-b.login
-    step proxy-b.connect
+    use proxy-b.establish
     step session-b
 }
```
