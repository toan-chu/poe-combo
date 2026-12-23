PRAGMA user_version = 1;
CREATE TABLE profile (
  id INTEGER PRIMARY KEY,
  account TEXT NOT NULL,
  league TEXT NOT NULL,
  UNIQUE (account, league)
);
-- profile đang chọn, đơn vị hiển thị, đã đọc cảnh báo, lúc được gọi lại trang trade, giờ các lượt gọi gần đây
CREATE TABLE setting (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
-- mỗi lần refresh hoàn tất là một dòng, dùng cho ô Tổng giá trị và Biểu đồ
CREATE TABLE refresh (
  id INTEGER PRIMARY KEY,
  profile_id INTEGER NOT NULL REFERENCES profile (id),
  source TEXT NOT NULL,
  finished_at INTEGER NOT NULL,
  priced_at INTEGER NOT NULL,
  chaos_per_divine REAL NOT NULL,
  total_divine REAL NOT NULL,
  unpriced_count INTEGER NOT NULL,
  missing_count INTEGER NOT NULL
);
CREATE INDEX refresh_by_time ON refresh (profile_id, finished_at);
-- icon tải về khi chạy; image là nguyên file WebP hoặc PNG, NULL là chưa tải được
CREATE TABLE icon (
  id INTEGER PRIMARY KEY,
  url TEXT NOT NULL UNIQUE,
  image BLOB
);
-- kho đang thu gọn; box là 'list' hoặc 'sale'
CREATE TABLE collapsed (
  profile_id INTEGER NOT NULL REFERENCES profile (id),
  box TEXT NOT NULL,
  stash TEXT NOT NULL,
  PRIMARY KEY (profile_id, box, stash)
) WITHOUT ROWID;
-- các dòng của ô Danh sách; unit_divine NULL là chưa có giá, approximate = 1 là giá có dấu ≈
CREATE TABLE refresh_line (
  refresh_id INTEGER NOT NULL REFERENCES refresh (id),
  line INTEGER NOT NULL,
  stash TEXT NOT NULL,
  item TEXT NOT NULL,
  base TEXT NOT NULL DEFAULT '',
  is_unique INTEGER NOT NULL DEFAULT 0,
  quantity INTEGER NOT NULL,
  unit_divine REAL,
  approximate INTEGER NOT NULL DEFAULT 0,
  icon_id INTEGER REFERENCES icon (id),
  PRIMARY KEY (refresh_id, line)
) WITHOUT ROWID;
-- các dòng của ô Đang treo bán; ask_divine NULL là chưa quy đổi được
CREATE TABLE sale_line (
  refresh_id INTEGER NOT NULL REFERENCES refresh (id),
  line INTEGER NOT NULL,
  stash TEXT NOT NULL,
  item TEXT NOT NULL,
  base TEXT NOT NULL DEFAULT '',
  rarity TEXT NOT NULL,
  ask_amount REAL NOT NULL,
  ask_currency TEXT NOT NULL,
  ask_divine REAL,
  PRIMARY KEY (refresh_id, line)
) WITHOUT ROWID;
-- code là mã ngắn như divine, exalted; dùng để quy đổi giá treo
CREATE TABLE price (
  league TEXT NOT NULL,
  kind TEXT NOT NULL,
  name TEXT NOT NULL,
  base TEXT NOT NULL DEFAULT '',
  variant TEXT NOT NULL DEFAULT '',
  corrupted INTEGER NOT NULL DEFAULT 0,
  code TEXT NOT NULL DEFAULT '',
  icon_url TEXT NOT NULL DEFAULT '',
  divine REAL NOT NULL,
  PRIMARY KEY (league, kind, name, base, variant, corrupted)
) WITHOUT ROWID;
CREATE TABLE price_fetch (
  league TEXT NOT NULL,
  kind TEXT NOT NULL,
  etag TEXT,
  fetched_at INTEGER NOT NULL,
  PRIMARY KEY (league, kind)
) WITHOUT ROWID;
