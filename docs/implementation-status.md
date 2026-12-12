# 実装状況

## 実装済みの機能・基盤

- JSTの所定時間帯における決定的な騎士団マッチング。
- 所属ロック、0人候補の除外、候補0件時のエラー記録と終了処理。
- GameServer容量を比較した割当、Preload要求、scheduled対戦の再調整。
- Kubernetes EndpointSliceによるPod UIDの取得と、継続不在となった所有先の割当解除。
- 運営用 mTLS Listener の `POST /v1/operations/coordinator/RetryUnassignedGuildBattleAssignment`。設定の `operations` に待受アドレス・証明書・クライアントCA・運営証明書の許可リストを明示した場合に利用できる。

## 未実装・未接続の機能と制限

個別仕様が未確定の運営操作、Scale-out Controller連携、Discord Bot通知は未接続です。GameServer側の騎士団戦runtime完成も必要です。

実装の変更時にこの一覧を更新してください。ここでいう実装済みは、実環境での結合検証完了を意味しません。
