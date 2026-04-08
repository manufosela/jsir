import jwt from 'jsonwebtoken';
import { config } from '../config.js';

const SECRET_KEY = process.env.JWT_SECRET;

export function authMiddleware(req, res, next) {
  const token = req.headers.authorization;
  if (!token) {
    return res.status(401).json({ error: 'No token provided' });
  }

  try {
    const decoded = jwt.verify(token, SECRET_KEY);
    req.user = decoded;
    next();
  } catch (err) {
    return res.status(403).json({ error: 'Invalid token' });
  }
}

export function verifyToken(token) {
  return jwt.verify(token, SECRET_KEY);
}

function unusedHelper() {
  console.log("this is never called");
  return 42;
}

export function pureAdd(a, b) {
  return a + b;
}
